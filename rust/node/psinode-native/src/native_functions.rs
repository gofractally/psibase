//! The native functions a service may import (`NativeFunctions.hpp`,
//! `NativeFunctions.cpp`): the object a wasm store holds, and
//! `psizam::engine::Host` for it.
//!
//! Each function applies the checks of the C++ in the order of the C++, and
//! fails with the C++ text: the order is observable through which error a
//! failing call reports, and the text through traces. A failure written
//! `abort_message` goes through the service-abort path (it sets
//! `service_abort`; its text is the service's bytes with nothing put
//! before them); a failure written `check` is the node's and is never
//! handed to a caller (plan 2.6).
//!
//! `NOTES.md` lists every function with its C++ source lines.

use crate::action_context::ActionContext;
use crate::bucket_set::{call_flags, Bucket, BucketSet, KvMode};
use crate::db::{Database, DatabaseCallbacks, KvResult};
use crate::db_mode::{check_db_access, check_open, get_db_write, DbMode, OpenRefused};
use crate::error::{check, check_as, Cause, Error, Result};
use crate::execution_context::{ExecutionContext, CALLER_SUDO, IS_LOCAL};
use crate::transaction_context::TransactionContext;
use psibase as nt;
use psibase::{
    AccountNumber, Action, CodeByHashRow, CodeRow, ConfigRow, DbId, NotifyRow,
    ScheduledSnapshotRow, StatusRow, WasmConfigRow,
};
use psio::pssz::Pssz;
use psizam::engine::{Host, HostContext, HostResult, Ptr, Span};
use std::rc::{Rc, Weak};

const WASI_ERRNO_INVAL: i32 = 28;
const WASI_ERRNO_NOSYS: i32 = 52;

/// C++ `numEventKinds` (`UiEvent.hpp`): the one in `ui_events`.
pub use crate::ui_events::NUM_EVENT_KINDS;
/// C++ `EventKind::ui`: the one kind a service can emit while the
/// transaction is aborting.
pub const EVENT_KIND_UI: u32 = 0;
/// C++ `maxUiEventSize` (`UiEvent.hpp:80-82`).
pub const MAX_UI_EVENT_SIZE: usize = 2 + 2 + 2 + 1 + 2 + 2 + 64 * 8 + (2 + 8 + 8 + 2 + 2048);
/// The most bytes of an abort the node keeps: the first of what a service
/// aborts with (doc/consensus/host-api.md, section 4). A caller is told of
/// these and given these, `getResult` holds these and a trace shows their
/// words. A consensus number since an abort can be an answer
/// (doc/consensus/claims-build.md, 3.5): every node has the same, the one
/// in the table of numbers (doc/consensus/host-api.json).
pub const MAX_ABORT_BYTES: usize = 4096;

/// What a store holds (C++ `ExecutionContextImpl : NativeFunctions`): the
/// state of one service in one transaction.
pub struct NativeFunctions {
    pub transaction_context: Weak<TransactionContext>,
    /// C++ `currentExecContext`.
    pub execution_context: Weak<ExecutionContext>,
    /// The service's code row, flags masked as `getCode` masks them.
    pub code: CodeRow,
    /// C++ `currentActContext`, as a stack: the last is the action that is
    /// running; those below are suspended in a call.
    pub act_stack: Vec<ActionContext>,
    pub result_key: Vec<u8>,
    pub result_value: Vec<u8>,
    pub buckets: BucketSet,
    /// The service runs for an index request, on an index thread: its
    /// host calls are held to `index_gas::RULES`.
    pub index_service: bool,
    /// The instance's `psibase_alloc` is running for a host call of its
    /// own: any host call it makes but `abortMessage` fails.
    pub in_alloc: bool,
    /// The instance is of verify code named by its hash, on the engines
    /// that count a claim's gas: its calls to the node are paid from the
    /// gas of its run (doc/consensus/claims-build.md, 4.1, "The node's
    /// calls").
    pub claim_gas: bool,
}

/// The destination rule (`doc/consensus/host-api.md`, section 1): the
/// answer `bytes`, of an object `full` bytes long, goes to the caller.
///
/// `dest_size > 0`: into the caller's `dest_size` bytes at `dest`, all of
/// which must be the instance's memory; at most that many are written and
/// the rest are left as they were; returns `full`. Otherwise the alloc
/// form: `dest` must be 0, at most `-dest_size` bytes (no cap for 0) are
/// placed where the instance's `psibase_alloc` says, called once with the
/// exact count and not at all for none; returns `(full << 32) | ptr`.
///
/// Everything the host call reads has been read before this is called.
fn deliver(
    cx: &mut HostContext<'_, NativeFunctions>,
    bytes: &[u8],
    full: usize,
    dest: u32,
    dest_size: i32,
) -> Result<i64> {
    if dest_size > 0 {
        let count = bytes.len().min(dest_size as usize);
        charge_copied(cx, count)?;
        let mut memory = cx.memory();
        let room = memory
            .slice_mut(Span {
                ptr: dest,
                len: dest_size as u32,
            })
            .map_err(|e| Error::caused(Cause::Argument, e.to_string()))?;
        room[..count].copy_from_slice(&bytes[..count]);
        return Ok(full as i64);
    }
    check_as(
        dest == 0,
        Cause::Argument,
        "a destination is given with no size",
    )?;
    let cap = if dest_size == 0 {
        usize::MAX
    } else {
        dest_size.unsigned_abs() as usize
    };
    let count = bytes.len().min(cap);
    if count == 0 {
        return Ok((full as i64) << 32);
    }
    charge_copied(cx, count)?;
    check_as(
        cx.has_entry(psizam::engine::EntryPoint::Alloc),
        Cause::Alloc,
        "the service has no psibase_alloc",
    )?;
    cx.host_mut().in_alloc = true;
    let made = cx.alloc(count as u32);
    cx.host_mut().in_alloc = false;
    let ptr = match made.map_err(Error::from)? {
        Some(ptr) => ptr,
        None => return Err(Error::caused(Cause::Stack, psizam::engine::STACK_OVERFLOW)),
    };
    // The memory is looked up again: the export may have grown it
    let mut memory = cx.memory();
    memory
        .copy_to(
            Span {
                ptr,
                len: count as u32,
            },
            &bytes[..count],
        )
        .map_err(|_| {
            Error::caused(
                Cause::Alloc,
                "psibase_alloc returned a range outside the memory",
            )
        })?;
    Ok(((full as i64) << 32) | i64::from(ptr))
}

/// The bytes of an answer from `offset` on: none past its end.
fn from_offset(bytes: &[u8], offset: u32) -> &[u8] {
    &bytes[(offset as usize).min(bytes.len())..]
}

/// An index service is charged for the bytes a host call reads or writes
/// (`index_gas::HOST_BYTE` each). Nothing for any other execution.
#[inline]
fn charge_bytes(cx: &mut HostContext<'_, NativeFunctions>, bytes: usize) -> Result<()> {
    if cx.host().index_service {
        check_as(
            cx.charge_gas((bytes as u64).saturating_mul(crate::index_gas::HOST_BYTE)),
            Cause::Gas,
            "the event is out of gas",
        )?;
    }
    Ok(())
}

/// The most entries, and the most merkle events, of one block: consensus.
/// PROVISIONAL until the work of the next block for them is measured.
pub const MAX_MERKLE_WRITES: usize = 10_000;

/// What a key with a merkle row adds to the storage its service is billed
/// for, whatever the key and the value: the row (20 + 20 bytes) and the fork
/// it puts in the tree (22 + 82). Removing the key takes it off again.
pub const MERKLE_KEY_COST: u64 = psibase::storage_cost(20, 20) + psibase::storage_cost(22, 82);

/// Lets a call of `merkleSet` (0) or `merkleEvent` (1) in, and counts it.
fn merkle_writes(tc: &TransactionContext, which: usize) -> Result<()> {
    tc.fail_if_told()?;
    let mode = db_mode_of(tc);
    check_as(
        !mode.is_subjective && mode.is_sync && mode.index.is_none(),
        Cause::Refused,
        "what can be proven is written by a transaction only",
    )?;
    let mut made = tc.merkle_entries.get();
    if tc.block_context.db.merkle_counts()[which] >= MAX_MERKLE_WRITES {
        return Err(tc.block_context.no_room(
            (made[which] as usize) < MAX_MERKLE_WRITES,
            "the block has no room for what the transaction makes provable",
            "transaction exceeds what a block may make provable",
        ));
    }
    made[which] += 1;
    tc.merkle_entries.set(made);
    Ok(())
}

/// THE BYTES THE NODE COPIES out of or into the memory of the caller, in
/// the calls verify code may make (`call`, `getResult`, `setRetval`,
/// `writeConsole`, `importHandles`, `exportHandles`). Verify code that is
/// counted pays `claim_draws::BYTE_COPIED` for each, before they are
/// copied: a run that cannot pay is over its budget
/// (doc/consensus/claims-build.md, 4.1, "The node's calls"). An index
/// service pays as for any call ([`charge_bytes`]).
#[inline]
fn charge_copied(cx: &mut HostContext<'_, NativeFunctions>, bytes: usize) -> Result<()> {
    if cx.host().claim_gas {
        return claim_charge(
            cx,
            (bytes as u64).saturating_mul(psizam::engine::claim_draws::BYTE_COPIED),
        );
    }
    charge_bytes(cx, bytes)
}

/// Draws, from the run of verify code that is counted, the pages the
/// calling instance grew by since it last paid
/// (`ExecutionContext::pay_grown_at_call`).
fn claim_grown(cx: &mut HostContext<'_, NativeFunctions>) -> Result<()> {
    let host = cx.host();
    let (Some(tc), Some(ec)) = (
        host.transaction_context.upgrade(),
        host.execution_context.upgrade(),
    ) else {
        return Ok(());
    };
    ec.pay_grown_at_call(&tc, cx)
}

/// Takes `gas` from the run of verify code that is counted. A run that
/// has less has none from here on and is over its budget.
#[inline]
fn claim_charge(cx: &mut HostContext<'_, NativeFunctions>, gas: u64) -> Result<()> {
    if cx.charge_gas(gas) {
        Ok(())
    } else {
        Err(crate::transaction_context::run_over())
    }
}

fn strict<T>(bytes: &[u8]) -> bool
where
    T: psio::pssz::PsszPack<Pssz> + psio::pssz::PsszValidate<Pssz>,
{
    psio::pssz::validate_strict::<Pssz, T>(bytes).is_ok()
}

fn valid<T>(bytes: &[u8]) -> bool
where
    T: psio::pssz::PsszPack<Pssz> + psio::pssz::PsszValidate<Pssz>,
{
    psio::validate_pssz::<T>(bytes).is_ok()
}

/// The table a native key is of: its first two bytes, most significant
/// first (`nativeTableOf`).
fn native_table_of(key: &[u8]) -> nt::NativeTable {
    (u16::from(key[0]) << 8) | u16::from(key[1])
}

// ── The checks of writes to the native databases (NativeFunctions.cpp:102-572) ──

fn verify_status_row(key: &[u8], value: &[u8]) -> Result<()> {
    check_as(
        strict::<StatusRow>(value),
        Cause::Argument,
        "StatusRow has invalid format",
    )?;
    // (What a service's put may change of the row before it is asked by
    // `verify_status_change`: the change it asks for and the root of
    // events, and nothing else.)
    check_as(
        key == psio::to_key(&nt::status_key()).as_slice(),
        Cause::Argument,
        "StatusRow has incorrect key",
    )
}

/// A service writes the status row: what it may ask of the consensus
/// (header-v2.md, L5). A change it asks for is one of the producers:
/// the verify services are the node's to announce, from the state. Its
/// claims are under verify services that the consensus has and the state
/// still has. In a block that announces the verify services, no change of
/// the producers is asked for. While a change is pending nothing is asked
/// (L6): the pending consensus stays as it is until it is the current
/// one.
///
/// A CHAIN'S FIRST BLOCK IS ASKED THE SAME, in the same order and the
/// same words, with one difference and no other: nothing is asked of the
/// claims of the change, which name verify services that the state has
/// and the consensus in office does not have yet. (The first change of a
/// chain sets both sides; its services side is the node's to write too,
/// where the block ends, so the change a put of that block asks for has
/// the verify services and their limits as in office: none. The row's
/// debug status is asked there as in any block: the row before has the
/// node's copy of the genesis record's, written when the genesis record
/// was read, before any service of the block ran.)
///
/// OF THE ROW A SERVICE WRITES ONE THING AND NO OTHER
/// (gofractally/psibase#3430): the change it asks for (`consensus.next`).
/// Every other member is the node's: the chain's id, the
/// head, the debug status, the consensus in office, and the rest of the
/// header being built, from which the block's end forms the block's own
/// header. The row as it may be is THE ROW BEFORE WITH THAT ONE TAKEN
/// FROM THE PUT, and the put is compared with it whole: a member the row
/// gains later is the node's until it is named here. Without this a put
/// wrote the number of the block being built, and with it what the
/// block's end took for the block a change is of.
///
/// THE BLOCK'S NUMBER IS THE NODE'S OWN, that of the header the block
/// context is building: not the row's and not the put's. With it a put is
/// asked whether a change is pending, and whether the change it asks for
/// is numbered for this block. A change of another number was not
/// announced by the block that took it, and a block's start made it
/// current by its number: a consensus in office that no header had
/// announced.
///
/// THE ROW BEFORE IS ALWAYS THERE. The node writes the status row before
/// any service of a block runs, a first block's too, and no service
/// removes it ([`verify_remove_constrained`]). A put that finds no row
/// before it, or one that is not a status row, is a put on a state the
/// node never makes: it is refused, not passed. What is in office is
/// held to the row before, and with none it would be held to nothing.
///
/// THE CONSENSUS IN OFFICE IS NOT A SERVICE'S TO WRITE
/// (doc/consensus/claims-build.md, 4.3, "Where limits are held"). A put
/// whose `consensus.current` is not the row's as it was is refused,
/// whatever it has as the change, IN A CHAIN'S FIRST BLOCK AS IN EVERY
/// OTHER. The node writes what is in office, by its own hand, where a
/// change ends: the change it then makes current is one a service asked
/// for (the producers) or one the node announced from the state (the
/// verify services, with the limits for proofs). Without this a service
/// put limits into the consensus in office that nothing had asked
/// anything of, alone or with a change that has them too (which the
/// checks below take for no change of the services' side): the block's
/// own header then announced them.
///
/// A first block needs no such put (gofractally/psibase#3430). The node
/// begins it with no consensus in office and a change of the block
/// itself pending; what its services ask goes into that change, the node
/// writes the verify services and the limits of the state into it where
/// the block ends, and the block, final by itself, is followed by one
/// that begins with the change in office. While the first block was
/// exempt, limits put in office by one of its services were asked by
/// nothing as long as they were in office, and a node that loaded the
/// block's state held them where a node that followed the chain's
/// headers held none. And a verify service listed in the change of such
/// a put, for an account the block did not touch, was announced without
/// its code being looked up: with no code row and the hash of stored
/// code, the block's end passed and the header carried no code, so that
/// no state could be made of it.
fn verify_status_change(
    tc: &TransactionContext,
    value: &[u8],
    old_value: Option<&[u8]>,
) -> Result<()> {
    use crate::header_validation::{
        check_claims_are_listed, claims_are_held, producers_differ, services_differ, CHANGES_BOTH,
        CHANGE_OF_ANOTHER_BLOCK, CHANGE_PENDING, CLAIM_WITHOUT_SERVICE, CURRENT_NOT_WRITTEN,
        NO_STATUS_ROW, REST_NOT_WRITTEN, SERVICES_NOT_WRITTEN,
    };
    let bc = &tc.block_context;
    let mut status: StatusRow = psio::from_pssz_trusted(value);
    // The row before, which the node wrote
    let Some(mut old) =
        old_value.and_then(|old| psio::pssz::try_from_pssz_trusted::<StatusRow>(old).ok())
    else {
        return Err(Error::caused(Cause::Argument, NO_STATUS_ROW));
    };
    // The chain's debug status is the genesis record's for good
    check_as(
        old.is_debug() == status.is_debug(),
        Cause::Argument,
        "the chain's debug status does not change",
    )?;
    // What is in office stays as the row before has it
    check_as(
        old.consensus.current == status.consensus.current,
        Cause::Argument,
        CURRENT_NOT_WRITTEN,
    )?;
    // The rest of the row is the node's. The row as it may be is the row
    // before with the member a service writes taken from the put: here the
    // change is taken out of both, and the two are compared whole.
    let old_next = old.consensus.next.take();
    let next = status.consensus.next.take();
    check_as(old == status, Cause::Argument, REST_NOT_WRITTEN)?;
    if old_next == next {
        return Ok(());
    }
    // The number of this block: the node's own, of the header it builds
    let block = bc.current.borrow().header.blockNum;
    // (One asked for in this block is not announced yet: it may be asked
    // for again, or not at all.)
    check_as(
        !old_next.is_some_and(|pending| pending.blockNum != block),
        Cause::Argument,
        CHANGE_PENDING,
    )?;
    let Some(next) = &next else {
        return Ok(());
    };
    // The block's end announces a change that has the block's number
    check_as(
        next.blockNum == block,
        Cause::Argument,
        CHANGE_OF_ANOTHER_BLOCK,
    )?;
    let current = &status.consensus.current;
    // The services side of a change is the node's to announce, from the
    // state: asked once, of every block, in one text.
    check_as(
        !services_differ(current, &next.consensus),
        Cause::Argument,
        SERVICES_NOT_WRITTEN,
    )?;
    // (The block that announces the verify services takes no change of
    // the producers: that would be a change of both sides.)
    check_as(
        !(bc.services_change_due.get() && producers_differ(current, &next.consensus)),
        Cause::Argument,
        CHANGES_BOTH,
    )?;
    // A first block's claims name verify services that the consensus in
    // office does not have yet: nothing is asked of them.
    if bc.is_genesis_block.get() {
        return Ok(());
    }
    // The claims rule, of the record that is written: every claim names
    // code of the record's own list. And the rule of 5.2 of
    // doc/consensus/claims-build.md: each such hash is held by an entry
    // of that list, as the state's rows are now (an entry whose account
    // lost its flag earlier in this block holds nothing).
    check_claims_are_listed(&next.consensus)
        // (The rule judges a block's header too, where no sender is to
        // blame, and gives no cause there. Here a sender asked: it is
        // told that what it sent is refused, as by the lines beside
        // this one.)
        .map_err(|refusal| Error::caused(Cause::Argument, refusal.what()))?;
    check_as(
        claims_are_held(&bc.db, &next.consensus)?,
        Cause::Argument,
        CLAIM_WITHOUT_SERVICE,
    )
}

/// THE CODE UNDER A PRODUCER'S CLAIM STAYS (doc/consensus/claims-build.md,
/// 5.2; header-v2.md, L5, read by hash). ONE RULE, STATED BY ITS RESULT:
/// after every write a service makes, every hash that a claim names, of
/// the record in office and of the pending one where a change is pending,
/// is held by an entry of that record's own list
/// (`header_validation::claims_are_held`). A write that leaves it false is
/// refused.
///
/// It is asked AFTER the row is written or removed, of the state as the
/// write leaves it: the put of a code row (its flag taken off, its code
/// replaced, its `vmType` changed), the removal of one, and the removal of
/// a row of stored code. No list of the ways a write can break the
/// sentence is kept: whatever was done to a row of the two tables, the
/// sentence is asked. What is refused here fails the transaction, whose
/// writes are undone with it.
///
/// The claims are read from the status row, which the node wrote before
/// any service ran and no service removes: a state without the row is one
/// the node never makes, and the write is refused there, not passed.
///
/// The first block is not held to it: no claim is in office, and the
/// claims of its change name code of a list the node writes where the
/// block ends.
fn check_claimed_code_stays(tc: &TransactionContext, key: &[u8]) -> Result<()> {
    use crate::header_validation::{claims_are_held, NO_STATUS_ROW, SERVICE_OF_A_CLAIM};
    if key.len() < 2 {
        return Ok(());
    }
    let table = native_table_of(key);
    if table != nt::CODE_TABLE && table != nt::CODE_BY_HASH_TABLE {
        return Ok(());
    }
    let bc = &tc.block_context;
    if bc.is_genesis_block.get() {
        return Ok(());
    }
    let Some(status) = bc
        .db
        .kv_get::<StatusRow, _>(StatusRow::DB, &nt::status_key())?
    else {
        return Err(Error::caused(Cause::Argument, NO_STATUS_ROW));
    };
    let held = claims_are_held(&bc.db, &status.consensus.current)?
        && match &status.consensus.next {
            Some(next) => claims_are_held(&bc.db, &next.consensus)?,
            None => true,
        };
    check_as(held, Cause::Argument, SERVICE_OF_A_CLAIM)
}

/// What an account's code row is refused with where it is flagged for
/// verify mode and names a code version that admits tail calls, or one
/// the node does not know.
pub const VERIFY_CODE_WITH_TAIL_CALLS: &str =
    "verify code is stored without tail calls: name version 1";

/// Verify code is stored without tail calls (doc/consensus/tail-calls.md,
/// section 1): the code that checks a claim is never code that may make
/// one, whatever version a chain stores code under by default. A row that
/// is flagged for verify mode names a version the node knows that admits
/// none: 0 or 1. Held on an account's code row wherever the node writes
/// or takes one (a write in a block, the services of the first block, a
/// row of a state delta, the verify services a header or a state's
/// consensus names), so that nothing leads to an account that verify mode
/// refuses to run (`ExecutionContext::new`).
pub(crate) fn check_verify_code_version(flags: u64, vm_version: u8) -> Result<()> {
    let without_tail_calls = psizam::admission::FloatProfile::of_vm_version(vm_version).is_some()
        && !psizam::admission::admits_tail_calls(vm_version);
    check_as(
        flags & CodeRow::IS_VERIFY == 0 || without_tail_calls,
        Cause::Argument,
        VERIFY_CODE_WITH_TAIL_CALLS,
    )
}

/// AN ACCOUNT WHOSE PRIMARY IS 0 IS NO ACCOUNT (gofractally/psibase#3374):
/// the numbers 0 to 255. The primary is the number with its lowest 8 bits
/// made zero (`AccountNumber::base`). No name's spelling is one of these
/// numbers; 1 to 255 have a text all the same, the sub-numbers of the
/// null primary (`#aaaaaaaaaaaaa+1` to `#aaaaaaaaaaaaa+255`). No block
/// and no state delta leaves a code row of one: a put of one in a block
/// is refused ([`verify_code_row`]), and so is a row of one in a state
/// delta ([`verify_native_row_of_delta`]), each after the row's key is
/// held to its account. The row of code entries of such a number is
/// refused in both by the library's check of that row
/// (`psibase::CodeEntriesRow::canonical`). A snapshot's rows are NOT held
/// one by one: the signed hash of the whole state stands for them
/// (gofractally/psibase#3379), so it is by that hash alone that a state
/// taken from a snapshot holds neither row. Whatever rows such a number
/// has, the state tree has no leaf for it
/// (`psibase::deployments::Leaf::of_rows`).
///
/// (A node's own services, the code rows of `nativeSubjective`, are not
/// held to this: they are in no block and no rule between nodes is about
/// them.)
pub const CODE_ROW_OF_NO_ACCOUNT: &str =
    "CodeRow is of no account: the primary of its account is 0";

fn check_code_row_account(code: &CodeRow) -> Result<()> {
    check_as(
        code.codeNum.base().value != 0,
        Cause::Argument,
        CODE_ROW_OF_NO_ACCOUNT,
    )
}

fn verify_code_row(
    tc: &TransactionContext,
    key: &[u8],
    value: &[u8],
    old_value: Option<&[u8]>,
) -> Result<()> {
    check_as(
        strict::<CodeRow>(value),
        Cause::Argument,
        "CodeRow has invalid format",
    )?;
    let code: CodeRow = psio::from_pssz_trusted(value);
    check_verify_code_version(code.flags, code.vmVersion)?;
    let mut old_is_auth = false;
    if let Some(old) = old_value {
        // A view over a row that was checked when it was written.
        if let Ok(old_code) = psio::pssz::try_from_pssz_trusted::<CodeRow>(old) {
            if old_code.flags & CodeRow::IS_VERIFY != 0 {
                old_is_auth = true;
            }
        }
    }
    let is_auth = code.flags & CodeRow::IS_VERIFY != 0;
    // (whether the row may change under a producer's claim is asked once
    // it is written: `check_claimed_code_stays`)
    if old_is_auth || is_auth {
        tc.block_context
            .modified_auth_accounts
            .borrow_mut()
            .insert(code.codeNum);
    }
    check_as(
        key == psio::to_key(&nt::code_key(code.codeNum)).as_slice(),
        Cause::Argument,
        "CodeRow has incorrect key",
    )?;
    check_code_row_account(&code)
}

fn verify_remove_code_row(tc: &TransactionContext, value: &[u8]) -> Result<()> {
    if let Ok(code) = psio::pssz::try_from_pssz_trusted::<CodeRow>(value) {
        if code.flags & CodeRow::IS_VERIFY != 0 {
            tc.block_context
                .modified_auth_accounts
                .borrow_mut()
                .insert(code.codeNum);
        }
    }
    Ok(())
}

fn verify_code_by_hash_row(key: &[u8], value: &[u8]) -> Result<()> {
    check_as(
        strict::<CodeByHashRow>(value),
        Cause::Argument,
        "CodeByHashRow has invalid format",
    )?;
    let code: CodeByHashRow = psio::from_pssz_trusted(value);
    let code_hash = psibase::sha256(&code.code);
    check_as(
        code.codeHash == code_hash,
        Cause::Argument,
        "CodeByHashRow has incorrect codeHash",
    )?;
    check_as(
        key == psio::to_key(&code.key()).as_slice(),
        Cause::Argument,
        "CodeByHashRow has incorrect key",
    )
}

/// A code row is being written: service code must pass the chain's
/// admission rule now, or the write (and the transaction) fails
/// (`admitStoredCode`). `local`: the row belongs to the node.
fn admit_stored_code(tc: &TransactionContext, key: &[u8], value: &[u8], local: bool) -> Result<()> {
    if key.len() < 2 {
        return Ok(());
    }
    if native_table_of(key) != nt::CODE_BY_HASH_TABLE {
        return Ok(());
    }
    // A view over bytes the write check has validated (native,
    // nativeSubjective: verify_code_by_hash_row runs first).
    let Ok(code) = psio::pssz::try_from_pssz_trusted::<CodeByHashRow>(value) else {
        return Ok(());
    };
    // Every code row holds one Brotli stream that inflates to exactly the
    // size stated for it; a module the chain runs (vmType 0) is then held
    // to the admission rule, as before.
    let module = stored_code_module(&code.code, code.inflatedSize)?;
    if code.vmType != 0 {
        return Ok(());
    }
    tc.admit_code(&code.codeHash, &module, code.vmVersion, local)
}

/// What a row of a database that is billed is counted as
/// (doc/consensus/storage-billing.md): the fixed function of the lengths
/// of its key and its value. A ROW OF STORED CODE is counted with, in
/// place of its value's length, the larger of that length and 4 times the
/// size its code inflates to: the compiled form a node keeps is about 4
/// times the module; and a stream may be longer than 4 times what it
/// inflates to (it can carry bytes that give no output), which is then
/// counted as any stored bytes are (doc/consensus/claims.md, section 5).
/// `value` is a row the write check has passed, or one that is stored
/// (C++ `storedRowCost`).
fn stored_row_cost(db: DbId, full_key: &[u8], value: &[u8]) -> u64 {
    let mut value_len = value.len() as u64;
    if is_stored_code(db, full_key) {
        if let Ok(code) = psio::pssz::try_from_pssz_trusted::<CodeByHashRow>(value) {
            value_len = value_len.max(4 * u64::from(code.inflatedSize));
        }
    }
    psibase::storage_cost(full_key.len() as u64, value_len)
}

/// Whether the key is of a row of stored code: table 3 of `native`.
fn is_stored_code(db: DbId, full_key: &[u8]) -> bool {
    db == DbId::Native && full_key.len() >= 2 && native_table_of(full_key) == nt::CODE_BY_HASH_TABLE
}

/// WHAT ONE WRITE ADDS TO THE TWO COUNTERS of the objective databases
/// (doc/consensus/storage-billing.md): `(added, removed)` for the row
/// under `full_key` that was `before` and is `after` (`None`: no row). A
/// row costs what [`stored_row_cost`] says; the write adds the difference
/// to one counter or the other.
///
/// A ROW OF STORED CODE IS NEVER COUNTED AS REMOVED, whether it is
/// removed or written over by a row that counts less. Code is shared: an
/// account that sets code another uploaded writes no code row and is
/// counted nothing, so whoever let go of it last would be counted the
/// removal of what another's transaction was counted for, or of what
/// nobody was (the rows the first block writes). Code is counted once,
/// when its row is written (C++ `countedChange`).
fn counted_change(
    db: DbId,
    full_key: &[u8],
    before: Option<&[u8]>,
    after: Option<&[u8]>,
) -> (u64, u64) {
    let cost = |value: Option<&[u8]>| value.map_or(0, |value| stored_row_cost(db, full_key, value));
    let (old, new) = (cost(before), cost(after));
    if new >= old {
        (new - old, 0)
    } else if is_stored_code(db, full_key) {
        (0, 0)
    } else {
        (0, old - new)
    }
}

/// THE NODE'S CHECK OF STORED CODE (doc/consensus/claims.md, section 5):
/// the module `code` holds, where the stated size is within the limit
/// and `code` is one Brotli stream that inflates to exactly
/// `inflated_size` bytes. The rule is the library's
/// (`psibase::stored_module`, the crate `psibase_code`), which the C++
/// node calls too (C++ `storedCodeModule`, over `psibase_code_c`): a
/// refusal has the library's text, fails the write, and with it the
/// transaction.
pub(crate) fn stored_code_module(code: &[u8], inflated_size: u32) -> Result<Vec<u8>> {
    psibase::stored_module(code, inflated_size)
        .map_err(|why| Error::caused(Cause::Code, why.to_string()))
}

fn verify_remove_code_by_hash_row(tc: &TransactionContext, value: &[u8]) {
    if let Ok(code) = psio::pssz::try_from_pssz_trusted::<CodeByHashRow>(value) {
        tc.block_context
            .removed_code
            .borrow_mut()
            .insert(nt::code_by_hash_key(
                &code.codeHash,
                code.vmType,
                code.vmVersion,
            ));
    }
}

fn verify_config_row(key: &[u8], value: &[u8]) -> Result<()> {
    check_as(
        strict::<ConfigRow>(value),
        Cause::Argument,
        "ConfigRow has invalid format",
    )?;
    let row: ConfigRow = psio::from_pssz_trusted(value);
    check_as(
        key == psio::to_key(&row.key()).as_slice(),
        Cause::Argument,
        "ConfigRow has incorrect key",
    )?;
    check_as(
        row.maxKeySize <= 128,
        Cause::Argument,
        "maxKeySize too big for the storage engine",
    )?;
    check_as(
        row.maxValueSize <= (15 << 20),
        Cause::Argument,
        "maxValueSize too big for the storage engine",
    )?;
    check_as(
        row.maxBlockSize >= 1024,
        Cause::Argument,
        "maxBlockSize too small to make progress",
    )?;
    check_as(
        row.maxBlockSize <= (8 << 20),
        Cause::Argument,
        "maxBlockSize too big to send to peers",
    )?;
    check_as(
        u64::from(row.maxUiEvents) + u64::from(row.maxHistoryEvents) <= (1u64 << 20),
        Cause::Argument,
        "maxUiEvents and maxHistoryEvents too big",
    )?;
    // The limits on calls (gofractally/psibase#2409): no deeper than a trace
    // can be encoded, and no lower than the transaction that sets them
    // again needs, whoever writes the row.
    match row.call_limits_error() {
        Some(error) => Err(Error::caused(Cause::Argument, error)),
        None => Ok(()),
    }
}

/// A write of the row of the index threads' settings
/// (`psibase::IndexConfigRow`).
fn verify_index_config_row(key: &[u8], value: &[u8]) -> Result<()> {
    check_as(
        strict::<psibase::IndexConfigRow>(value),
        Cause::Argument,
        "IndexConfigRow has invalid format",
    )?;
    let row: psibase::IndexConfigRow = psio::from_pssz_trusted(value);
    check_as(
        key == psio::to_key(&row.key()).as_slice(),
        Cause::Argument,
        "IndexConfigRow has incorrect key",
    )?;
    check_as(
        row.maxCannotFailEventsPerBlock <= crate::index_threads::MAX_BLOCK_INDEX_EVENTS,
        Cause::Argument,
        "maxCannotFailEventsPerBlock is more than the index requests a block may hold",
    )
}

/// `psibase::VMOptions` as the admission crate's type: the same 28 members
/// in the same order.
pub fn vm_options(options: &psibase::VMOptions) -> psizam::admission::VmOptions {
    let mut result = psizam::admission::VmOptions::default();
    let values = options.as_array();
    debug_assert_eq!(values.len(), psizam::admission::VmOptions::MEMBERS.len());
    for (member, value) in psizam::admission::VmOptions::MEMBERS.iter().zip(values) {
        (member.set)(&mut result, value);
    }
    result
}

/// THE MOST PAGES OF MEMORY A CHAIN'S LIMITS FOR PROOFS MAY ALLOW
/// (doc/consensus/claims-build.md, 4.1, "Memory"): 32 MiB for the
/// instance of a claim's code. Limits for proofs with more are refused
/// wherever a node takes limits from ([`check_limits`]). The limits for
/// transactions keep the ceiling of the engine, 65,536.
pub const PROOF_PAGES_CEILING: u32 = 512;

/// THE MOST ELEMENTS A CHAIN'S LIMITS FOR PROOFS MAY ALLOW A TABLE
/// (doc/consensus/claims-build.md, 4.1, "Tables"): the default of the
/// member. A table's elements are not charged to a claim's budget, so
/// what a run can be granted of them has to be bounded on every chain,
/// and by a figure the `setup` of a check pays for: code has one table
/// at the most, the table holds no more than the limits allow, and the
/// limits allow no more than this. Limits for proofs with more are
/// refused wherever a node takes limits from ([`check_limits`]). The
/// limits for transactions keep the ceiling of every table, what a slot
/// of the engine's instance pool holds, 65,536.
pub const PROOF_TABLE_ELEMENTS_CEILING: u32 = 8192;

/// THE LIMITS OF `table` ON THIS STATE: its row, and where the chain
/// holds none `WasmConfigRow::default_for(table)`. The one reader of a
/// missing row: what code is admitted and run under, and what a block's
/// header says of the limits for proofs.
pub fn wasm_config_of(db: &Database, table: nt::NativeTable) -> Result<WasmConfigRow> {
    Ok(db
        .kv_get::<WasmConfigRow, _>(WasmConfigRow::DB, &WasmConfigRow::key(table))?
        .unwrap_or_else(|| WasmConfigRow::default_for(table)))
}

/// WHAT LIMITS A TABLE MAY HOLD, WHOEVER WOULD PUT THEM THERE
/// (doc/consensus/claims-build.md, 4.3): at least one execution memory
/// and no more than every node has room for, no member above its
/// ceiling, for proofs no more pages and no more elements of a table
/// than their own ceilings, the stack that an entry of a run under the
/// table costs at the least, and no more than the engine's own types
/// hold.
///
/// ONE FUNCTION FOR THE THREE PLACES A NODE TAKES LIMITS FROM: a
/// service's write of a row ([`verify_wasm_config_row`]); a header that
/// changes the limits for proofs, when the node makes the state of that
/// header (`header_validation::check_announced_limits`); and the two rows
/// of a state that a snapshot file gives (the loader of the file, which
/// asks [`verify_wasm_config_row`] of each). The answer is the words of
/// the first rule that fails, in the order below, the same in the three
/// places; each place gives them the kind of its own failure.
pub fn check_limits(
    table: nt::NativeTable,
    row: &WasmConfigRow,
) -> std::result::Result<(), String> {
    // How many services an execution other than a transaction may call,
    // and calls in another run mode inside a transaction: at least one,
    // and no more than every node can give memory to, whoever writes the
    // row.
    if let Some(error) = row.execution_memories_error() {
        return Err(error.to_string());
    }
    // checkVMOptionCeilings, then the constructor of NativeVMOptions.
    vm_options(&row.vmOptions)
        .check_ceilings()
        .map_err(|e| e.to_string())?;
    // The limits for proofs have a ceiling of their own for the pages,
    // asked after the ceilings every table has.
    if table == nt::PROOF_WASM_CONFIG_TABLE && row.vmOptions.max_pages > PROOF_PAGES_CEILING {
        return Err(format!(
            "wasm configuration for proofs: max_pages is {}, above its ceiling of {}",
            row.vmOptions.max_pages, PROOF_PAGES_CEILING
        ));
    }
    // And one for the elements of a table, asked after that of the
    // pages: what a claim's run is granted of them is paid by no count.
    if table == nt::PROOF_WASM_CONFIG_TABLE
        && row.vmOptions.max_table_elements > PROOF_TABLE_ELEMENTS_CEILING
    {
        return Err(format!(
            "wasm configuration for proofs: max_table_elements is {}, above its ceiling of {}",
            row.vmOptions.max_table_elements, PROOF_TABLE_ELEMENTS_CEILING
        ));
    }
    // The floor of the stack: what an entry of a run under this table
    // costs at the least. Under limits with less no such run is entered,
    // whatever the code is: no claim is accepted under such limits for
    // proofs, and under such limits for services no transaction runs,
    // not the one that would mend them
    // (doc/consensus/claims-build.md, 4.3, B2d).
    crate::transaction_context::check_stack_floor(table, &row.vmOptions)
        .map_err(|e| e.to_string())?;
    if row.vmOptions.max_pages > 65536 {
        return Err("native WASM policy exceeds memory32 page limit".to_string());
    }
    if row.vmOptions.max_stack_bytes > i32::MAX as u32 {
        return Err("native WASM stack policy exceeds signed code-offset limit".to_string());
    }
    Ok(())
}

/// A row of limits as bytes, where a service writes it and where a
/// snapshot file gives it: its form, its key, then [`check_limits`].
pub fn verify_wasm_config_row(table: nt::NativeTable, key: &[u8], value: &[u8]) -> Result<()> {
    check_as(
        strict::<WasmConfigRow>(value),
        Cause::Argument,
        "WasmConfigRow has invalid format",
    )?;
    let row: WasmConfigRow = psio::from_pssz_trusted(value);
    check_as(
        key == psio::to_key(&WasmConfigRow::key(table)).as_slice(),
        Cause::Argument,
        "WasmConfigRow has incorrect key",
    )?;
    check_limits(table, &row).map_err(|words| Error::caused(Cause::Argument, words))
}

fn verify_scheduled_snapshot_row(key: &[u8], value: &[u8]) -> Result<()> {
    check_as(
        strict::<ScheduledSnapshotRow>(value),
        Cause::Argument,
        "ScheduledSnapshotRow has invalid format",
    )?;
    let row: ScheduledSnapshotRow = psio::from_pssz_trusted(value);
    check_as(
        key == psio::to_key(&row.key()).as_slice(),
        Cause::Argument,
        "ScheduledSnapshotRow has incorrect key",
    )
}

/// A row of an account's further code entries (native table 34,
/// gofractally/psibase#3374): `value` under `key` is held to the table's
/// canonical form, whoever writes it, in a block and in a delta a joiner
/// applies. The rule and the text of each refusal are the library's
/// (`psibase::CodeEntriesRow::canonical`), the one check the service that
/// writes the rows makes too. The node gives no kind and no hash any
/// meaning.
fn verify_code_entries_row(key: &[u8], value: &[u8]) -> Result<()> {
    nt::CodeEntriesRow::canonical(key, value)
        .map(|_| ())
        .map_err(|refusal| Error::caused(Cause::Argument, refusal.to_string()))
}

/// `verifyWriteConstrained`: a write to `native`. A table this node does not
/// know stops it following the chain (the tripwire of common `db.hpp`).
fn verify_write_constrained(
    tc: &TransactionContext,
    key: &[u8],
    value: &[u8],
    existing: Option<&[u8]>,
) -> Result<()> {
    check_as(
        key.len() >= 2,
        Cause::Argument,
        "Unrecognized key in nativeConstrained",
    )?;
    let table = native_table_of(key);
    if table == nt::STATUS_TABLE {
        verify_status_row(key, value)?;
        verify_status_change(tc, value, existing)
    } else if table == nt::CODE_TABLE {
        verify_code_row(tc, key, value, existing)
    } else if table == nt::CODE_BY_HASH_TABLE {
        verify_code_by_hash_row(key, value)
    } else if table == nt::CONFIG_TABLE {
        verify_config_row(key, value)
    } else if table == nt::TRANSACTION_WASM_CONFIG_TABLE || table == nt::PROOF_WASM_CONFIG_TABLE {
        verify_wasm_config_row(table, key, value)
    } else if table == nt::NOTIFY_TABLE {
        // The notifyTable is only processed subjectively
        Ok(())
    } else if table == nt::SCHEDULED_SNAPSHOT_TABLE {
        verify_scheduled_snapshot_row(key, value)
    } else if table == nt::INDEX_CONFIG_TABLE {
        verify_index_config_row(key, value)
    } else if table == nt::CLAIM_GAS_TABLE {
        let block = tc.block_context.current.borrow().header.blockNum;
        verify_claim_gas_put(key, value, existing, block)?;
        // G6, after G5 and like it before the put's condition is looked
        // at: a put whose pair differs from the record there is held to
        // the proofs of the transaction that makes it.
        let put = psio::from_pssz_trusted::<nt::ClaimGasRow>(value).record();
        if put.current == claim_gas_record_of(existing)?.current {
            return Ok(());
        }
        claim_gas_changed_by(put.current, &tc.proofs.borrow())
    } else if table == nt::CODE_ENTRY_TABLE {
        verify_code_entries_row(key, value)
    } else {
        debug_assert!(!service_written_native_table(table));
        Err(Error::caused(
            Cause::Argument,
            "Unrecognized key in nativeConstrained",
        ))
    }
}

/// The texts of [`verify_native_row_of_delta`] for the two tables the node
/// alone writes.
pub const DELTA_COMMIT_ROW_FORMAT: &str = "DeltaCommitRow has invalid format";
pub const DELTA_COMMIT_ROW_KEY: &str = "DeltaCommitRow has incorrect key";
pub const DELTA_ATTEST_ROW_FORMAT: &str = "DeltaAttestRow has invalid format";
pub const DELTA_ATTEST_ROW_KEY: &str = "DeltaAttestRow has incorrect key";
/// The same for the record of recent blocks (table 30).
pub const RECENT_BLOCK_ROW_FORMAT: &str = "RecentBlockRow has invalid format";
pub const RECENT_BLOCK_ROW_KEY: &str = "RecentBlockRow has incorrect key";
pub const RECENT_BLOCK_ROW_SLOT: &str = "RecentBlockRow's block does not write its slot";

/// The texts of a put of the claim gas record's row (native table 32,
/// doc/consensus/claims-build.md, 4.2) for its form and its key, and of
/// its removal. The texts of the record's own rule are the library's
/// (`psibase::claim_gas::NotWritten`).
pub const CLAIM_GAS_ROW_FORMAT: &str = "ClaimGasRow has invalid format";
pub const CLAIM_GAS_ROW_KEY: &str = "ClaimGasRow has incorrect key";
pub const CLAIM_GAS_ROW_REMOVED: &str = "the claim gas record is not removed";

/// The row of the claim gas record that `value` under `key` is: its bytes
/// exactly a packing of the row (G1), its key the table's one key (G2).
fn verify_claim_gas_row(key: &[u8], value: &[u8]) -> Result<nt::ClaimGasRow> {
    check_as(
        strict::<nt::ClaimGasRow>(value),
        Cause::Argument,
        CLAIM_GAS_ROW_FORMAT,
    )?;
    let row: nt::ClaimGasRow = psio::from_pssz_trusted(value);
    check_as(
        key == psio::to_key(&nt::claim_gas_key()).as_slice(),
        Cause::Argument,
        CLAIM_GAS_ROW_KEY,
    )?;
    Ok(row)
}

/// The record a chain is held to whose row of the claim gas record is
/// `row`: the default record where it has none.
fn claim_gas_record_of(row: Option<&[u8]>) -> Result<psibase::claim_gas::Record> {
    match row {
        None => Ok(psibase::claim_gas::DEFAULT_RECORD),
        Some(bytes) => psio::from_pssz::<nt::ClaimGasRow>(bytes)
            .map(|row| row.record())
            .map_err(|e| Error::msg(format!("row does not decode: {e}"))),
    }
}

/// A service's put of the row of the claim gas record
/// (doc/consensus/claims-build.md, 4.2), in the block with the number
/// `block`, where `existing` is the row under `key` before the put. In
/// this order: the row's form (G1) and its key (G2); then the record's own
/// rule, which is the library's (`psibase::claim_gas::written`, G3 to G5):
/// a put that keeps the pair in force keeps the whole record, and one
/// that changes the pair is made no sooner than 1,048,576 blocks after
/// the last change and is the record changed in this block. No value of
/// the limit or the setup is refused. A refusal fails the put and its
/// transaction.
pub fn verify_claim_gas_put(
    key: &[u8],
    value: &[u8],
    existing: Option<&[u8]>,
    block: psibase::BlockNum,
) -> Result<()> {
    let row = verify_claim_gas_row(key, value)?;
    // (the key is the table's one key: `existing` is the record's row)
    let before = claim_gas_record_of(existing)?;
    psibase::claim_gas::written(&before, &row.record(), block)
        .map_err(|refusal| Error::caused(Cause::Argument, refusal.to_string()))
}

/// G6 (doc/consensus/claims-build.md, 4.2): whether the transaction a
/// context runs may make the put that changes the claim gas pair to `put`.
/// It has a claim, and its own proofs are accepted under the pair it
/// writes as they were under the pair in force, by what the check of its
/// proofs left: the runs are not made again (the library's
/// `claim_gas::changed_by`). A run that is no transaction whose proofs
/// were checked changes no pair.
///
/// The rule refuses for four things, in this order: the transaction has
/// no claim; its budget does not cover its setups under the pair written;
/// one of its runs is over what that leaves; its runs together are. The
/// first two need no run: A NODE THAT RAN NO CODE OF THE TRANSACTION'S
/// CLAIMS ASKS THOSE TWO (`ProofsOf::NotRun`), by the same function, with
/// runs that used nothing; the last two it takes on the producers' word.
pub fn claim_gas_changed_by(
    put: psibase::claim_gas::Pair,
    proofs: &crate::transaction_context::ProofsOf,
) -> Result<()> {
    use crate::transaction_context::ProofsOf;
    use psibase::claim_gas::{changed_by, NotWritten, Run};
    let answer = match proofs {
        ProofsOf::NotJudged => return Ok(()),
        ProofsOf::Unchecked => Err(NotWritten::NoClaim),
        ProofsOf::Checked(checked) => changed_by(put, checked.budget, &checked.runs),
        ProofsOf::NotRun { budget, claims } => {
            changed_by(put, *budget, &vec![Run::default(); *claims])
        }
    };
    answer.map_err(|refusal| Error::caused(Cause::Argument, refusal.to_string()))
}

/// The claim gas record of the state `database` reads: the row of native
/// table 32, or the default record where the chain never wrote one. A row
/// that is not a row of the table is an error: no put and no delta leaves
/// one.
pub fn claim_gas_record(database: &Database) -> Result<psibase::claim_gas::Record> {
    let row = database.kv_get_raw(nt::ClaimGasRow::DB, &psio::to_key(&nt::claim_gas_key()))?;
    claim_gas_record_of(row.as_deref())
}

/// A row of `native` in a state delta or a delta set a joiner applies
/// (`value`: the row as it is after the record; `None`: a removal). It is
/// held to what a write in a block gets ([`verify_write_constrained`]),
/// without what needs the block (the row before, the sender), and for
/// the tables the node alone writes (25, 26, 30) to the row's own form
/// and key: no block could have left any other row in `native`. A row of
/// the record of recent blocks (30) is also held to its slot (the block
/// its id names is one that writes it) and is never removed. A row of
/// stored code is held to the stored-code rule as a write is (its stated size
/// within the limit, its code one Brotli stream that inflates to exactly
/// that size: doc/consensus/claims.md, section 5), so every code row a
/// node holds from a block or a delta states the size of its code. Code
/// is not admitted or compiled here: a node that joined admits a code
/// when it first runs it, as a node that was started on a snapshot does.
/// The row of the claim gas record (32), which a service writes, is held
/// to its form and its key and is never removed; that the record changed
/// by its rule needs the row before and the block, and is held by the
/// nodes that ran the blocks. The status row (1) is held to its form and
/// its key and is never removed either; what a service's put of it may
/// change needs the row before and the block ([`verify_status_change`]),
/// and is held by the nodes that ran the blocks.
///
/// A code row is held to its account too, as a put of it in a block is:
/// no row is of a number that is no account ([`CODE_ROW_OF_NO_ACCOUNT`]).
///
/// The refusal is `state delta: native table N: ` and the write check's
/// own text.
pub fn verify_native_row_of_delta(key: &[u8], value: Option<&[u8]>) -> Result<()> {
    if key.len() < 2 {
        return Err(Error::msg(
            "state delta: native table none: Unrecognized key in nativeConstrained",
        ));
    }
    let table = native_table_of(key);
    let checked = (|| {
        // (The two rows of event roots are never removed.)
        if let (nt::EVENT_ROOT_TABLE, Some(value)) = (table, value) {
            return check(
                (key == psio::to_key(&nt::event_root_key())
                    && psibase::exact_pssz::<nt::EventRootRow>(value).is_ok())
                    || (key == psio::to_key(&nt::proven_roots_key())
                        && psibase::exact_pssz::<nt::ProvenRootsRow>(value).is_ok()),
                "invalid row of the event root",
            );
        }
        let Some(value) = value else {
            // (The status row is never removed either: the node writes
            // it where every block ends, so the delta of no block has
            // its removal, and no service removes it in a block.)
            return check_as(
                (service_written_native_table(table)
                    && table != nt::CLAIM_GAS_TABLE
                    && key != psio::to_key(&nt::status_key()).as_slice())
                    || table == nt::DELTA_COMMIT_TABLE
                    || table == nt::DELTA_ATTEST_TABLE,
                Cause::Argument,
                "Unrecognized key in nativeConstrained",
            );
        };
        if table == nt::STATUS_TABLE {
            verify_status_row(key, value)
        } else if table == nt::CODE_TABLE {
            check_as(
                strict::<CodeRow>(value),
                Cause::Argument,
                "CodeRow has invalid format",
            )?;
            let code: CodeRow = psio::from_pssz_trusted(value);
            // (needs no block: a rule of the row alone)
            check_verify_code_version(code.flags, code.vmVersion)?;
            check_as(
                key == psio::to_key(&nt::code_key(code.codeNum)).as_slice(),
                Cause::Argument,
                "CodeRow has incorrect key",
            )?;
            check_code_row_account(&code)
        } else if table == nt::CODE_BY_HASH_TABLE {
            verify_code_by_hash_row(key, value)?;
            // The stored-code rule, as a write in a block holds a row to
            // it: the size within the limit, one Brotli stream, and that
            // stream inflating to exactly the size. The module is not
            // kept: nothing is admitted here.
            let code: CodeByHashRow = psio::from_pssz_trusted(value);
            stored_code_module(&code.code, code.inflatedSize).map(|_| ())
        } else if table == nt::CONFIG_TABLE {
            verify_config_row(key, value)
        } else if table == nt::TRANSACTION_WASM_CONFIG_TABLE || table == nt::PROOF_WASM_CONFIG_TABLE
        {
            verify_wasm_config_row(table, key, value)
        } else if table == nt::NOTIFY_TABLE {
            Ok(())
        } else if table == nt::SCHEDULED_SNAPSHOT_TABLE {
            verify_scheduled_snapshot_row(key, value)
        } else if table == nt::INDEX_CONFIG_TABLE {
            verify_index_config_row(key, value)
        } else if table == nt::DELTA_COMMIT_TABLE {
            check_as(
                strict::<nt::DeltaCommitRow>(value),
                Cause::Argument,
                DELTA_COMMIT_ROW_FORMAT,
            )?;
            let row: nt::DeltaCommitRow = psio::from_pssz_trusted(value);
            check_as(
                key == psio::to_key(&nt::delta_commit_key(row.through, row.producer)).as_slice(),
                Cause::Argument,
                DELTA_COMMIT_ROW_KEY,
            )
        } else if table == nt::DELTA_ATTEST_TABLE {
            check_as(
                strict::<nt::DeltaAttestRow>(value),
                Cause::Argument,
                DELTA_ATTEST_ROW_FORMAT,
            )?;
            check_as(
                key == psio::to_key(&nt::delta_attest_key()).as_slice(),
                Cause::Argument,
                DELTA_ATTEST_ROW_KEY,
            )
        } else if table == nt::RECENT_BLOCK_TABLE {
            check_as(
                strict::<nt::RecentBlockRow>(value),
                Cause::Argument,
                RECENT_BLOCK_ROW_FORMAT,
            )?;
            let row: nt::RecentBlockRow = psio::from_pssz_trusted(value);
            check_as(
                key == psio::to_key(&row.key()).as_slice(),
                Cause::Argument,
                RECENT_BLOCK_ROW_KEY,
            )?;
            check_as(
                row.block_writes_its_slot(),
                Cause::Argument,
                RECENT_BLOCK_ROW_SLOT,
            )
        } else if table == nt::CLAIM_GAS_TABLE {
            verify_claim_gas_row(key, value).map(|_| ())
        } else if table == nt::CODE_ENTRY_TABLE {
            verify_code_entries_row(key, value)
        } else {
            Err(Error::caused(
                Cause::Argument,
                "Unrecognized key in nativeConstrained",
            ))
        }
    })();
    checked.map_err(|e| Error::msg(format!("state delta: native table {table}: {e}")))
}

/// `verifyWriteSubjective`: a write to `nativeSubjective` by the service
/// whose code is `writer` (`writer_is_local`: the node's own code, not the
/// chain's).
fn verify_write_subjective(
    db: &Database,
    writer: AccountNumber,
    writer_is_local: bool,
    key: &[u8],
    value: &[u8],
) -> Result<()> {
    check_as(
        key.len() >= 2,
        Cause::Argument,
        "Unrecognized key in nativeSubjective",
    )?;
    let table = native_table_of(key);
    if table == nt::NOTIFY_TABLE {
        if valid::<NotifyRow>(value) {
            let row: NotifyRow = psio::from_pssz_trusted(value);
            if row.type_ == psibase::notify_type::NEXT_TRANSACTION {
                db.set_callback_flags(DatabaseCallbacks::NEXT_TRANSACTION_FLAG);
            }
        }
        Ok(())
    } else if table == nt::CODE_TABLE {
        check_as(
            strict::<CodeRow>(value),
            Cause::Argument,
            "CodeRow has invalid format",
        )?;
        let code: CodeRow = psio::from_pssz_trusted(value);
        check_as(
            key == psio::to_key(&nt::code_key(code.codeNum)).as_slice(),
            Cause::Argument,
            "CodeRow has incorrect key",
        )
    } else if table == nt::CODE_BY_HASH_TABLE {
        verify_code_by_hash_row(key, value)
    } else if table == nt::RUN_TABLE {
        if valid::<psibase::RunRow>(value) {
            db.set_callback_flags(DatabaseCallbacks::RUN_QUEUE_FLAG);
        }
        Ok(())
    } else if table == nt::MARKED_OUTLET_TABLE {
        check_marked_outlet_writer(writer, writer_is_local)?;
        check_as(
            strict::<nt::MarkedOutletRow>(value),
            Cause::Argument,
            "MarkedOutletRow has invalid format",
        )?;
        check_as(
            key == psio::to_key(&nt::marked_outlet_key()).as_slice(),
            Cause::Argument,
            "MarkedOutletRow has incorrect key",
        )?;
        db.set_callback_flags(DatabaseCallbacks::MARKED_OUTLET_FLAG);
        Ok(())
    } else {
        Err(Error::caused(
            Cause::Argument,
            "Unrecognized key in nativeSubjective",
        ))
    }
}

/// The local service that is handed the marked UI events of irreversible
/// blocks (gofractally/psibase#2856).
pub const NOTIFY_SERVICE: AccountNumber = psibase::account!("x-notify");

/// C++ `checkMarkedOutletWriter`: who may write or remove the
/// `MarkedOutletRow`, the row that turns the hand-off of marked events on
/// and off. It is taken from the code of the local service `x-notify`
/// only: any local service that is privileged can hold a handle to
/// `nativeSubjective`, and a chain service that has the name is not the
/// node's `x-notify`.
pub fn check_marked_outlet_writer(writer: AccountNumber, writer_is_local: bool) -> Result<()> {
    check(
        writer_is_local && writer == NOTIFY_SERVICE,
        "Only x-notify may turn the hand-off of marked events on or off",
    )
}

/// `verifyRemoveSubjective`: a removal from `nativeSubjective`. The one
/// row whose removal the node acts on is the `MarkedOutletRow`: taking it
/// away turns the hand-off off, and is its writer's alone.
fn verify_remove_subjective(
    db: &Database,
    writer: AccountNumber,
    writer_is_local: bool,
    key: &[u8],
) -> Result<()> {
    if key.len() >= 2 && native_table_of(key) == nt::MARKED_OUTLET_TABLE {
        check_marked_outlet_writer(writer, writer_is_local)?;
        db.set_callback_flags(DatabaseCallbacks::MARKED_OUTLET_FLAG);
    }
    Ok(())
}

/// The local service whose check says that a request is an admin's.
pub const ADMIN_SERVICE: AccountNumber = psibase::account!("x-admin");

/// An `AdminSocketRow` is a message, not a row: the local service x-admin
/// writes it once its check of the request on socket `fd` has passed, and
/// the node answers a request for one of its own addresses (`/native/...`)
/// only when its socket was said to be an admin's. It is taken from
/// x-admin's code only: any local service that is privileged can hold a
/// handle to `nativeSession`, and a chain service that has the name is not
/// the node's x-admin. Nothing is stored. A socket that is gone, or that
/// another thread has, is not marked: its request is then not answered.
fn apply_admin_socket(
    tc: &TransactionContext,
    writer: AccountNumber,
    writer_is_local: bool,
    key: &[u8],
    value: &[u8],
) -> Result<()> {
    check(
        writer_is_local && writer == ADMIN_SERVICE,
        "Only x-admin may say that a request is an admin's",
    )?;
    check_as(
        strict::<psibase::AdminSocketRow>(value),
        Cause::Argument,
        "AdminSocketRow has invalid format",
    )?;
    let row: psibase::AdminSocketRow = psio::from_pssz_trusted(value);
    check_as(
        key == psio::to_key(&row.key()).as_slice(),
        Cause::Argument,
        "AdminSocketRow has incorrect key",
    )?;
    if let Some(socket) = tc
        .block_context
        .system_context
        .sockets()
        .and_then(|sockets| sockets.get(row.fd))
    {
        socket.base().say_admin();
    }
    Ok(())
}

/// `verifyWriteSession`: a write to `nativeSession` by the service whose
/// code is `writer` (`writer_is_local`: the node's own code, not the
/// chain's). `Ok(false)`: the write was consumed and must not be stored.
///
/// A `SocketRow` can be rewritten unchanged, or from `WebSocketInfo` to
/// `P2PSocketInfo` with the same endpoint, which hands the socket to the
/// peer manager (`socketEnableP2P`). A `SocketIdentityRow` and a
/// `RunOriginRow` are messages: checked (who writes them, their form, and
/// for a run origin that the run exists) and dropped. What the C++ then
/// records in its usage meter is in `usage_meter.rs`.
fn verify_write_session(
    tc: &TransactionContext,
    writer: AccountNumber,
    writer_is_local: bool,
    key: &[u8],
    value: &[u8],
) -> Result<bool> {
    let db = &tc.block_context.db;
    check_as(
        key.len() >= 2,
        Cause::Argument,
        "Unrecognized key in nativeSession",
    )?;
    let table = native_table_of(key);
    if table == nt::SOCKET_TABLE {
        let Some(existing) = db.kv_get_raw(DbId::NativeSession, key)? else {
            return Err(Error::caused(Cause::Argument, "Cannot write a new socket"));
        };
        check_as(
            strict::<psibase::SocketRow>(value),
            Cause::Argument,
            "SocketRow has invalid format",
        )?;
        let old = psio::pssz::try_from_pssz_trusted::<psibase::SocketRow>(&existing)
            .map_err(|_| Error::caused(Cause::Argument, "SocketRow has invalid format"))?;
        let row: psibase::SocketRow = psio::from_pssz_trusted(value);
        if old.fd != row.fd {
            return Err(Error::caused(
                Cause::Argument,
                "SocketRow has incorrect key",
            ));
        }
        if let (
            psibase::SocketInfo::WebSocketInfo(old_info),
            psibase::SocketInfo::P2PSocketInfo(new_info),
        ) = (&old.info, &row.info)
        {
            if old_info.endpoint == new_info.endpoint && old_info.tls == new_info.tls {
                // The socket is handed to the peer manager.
                let Some(sockets) = tc.block_context.system_context.sockets() else {
                    return Err(Error::caused(Cause::Refused, "P2P not supported"));
                };
                let err = db.socket_enable_p2p(row.fd, &sockets)?;
                if err != 0 {
                    return Err(Error::caused(
                        Cause::Refused,
                        format!("Socket cannot enable P2P: {err}"),
                    ));
                }
                return Ok(true);
            }
        }
        if psio::to_pssz(&old.info) != psio::to_pssz(&row.info) {
            return Err(Error::caused(
                Cause::Argument,
                "Invalid update to SocketRow",
            ));
        }
    } else if table == nt::ENV_TABLE {
        // Native doesn't do anything with the env table.
    } else if table == nt::HOST_CONFIG_TABLE {
        check_as(
            valid::<psibase::HostConfigRow>(value),
            Cause::Argument,
            "HostConfigRow has invalid format",
        )?;
        check_as(
            key == psio::to_key(&nt::host_config_key()).as_slice(),
            Cause::Argument,
            "HostConfigRow has incorrect key",
        )?;
        if let Some(callbacks) = tc
            .block_context
            .system_context
            .shared_database
            .get_callbacks()
        {
            if let Some(validate) = &callbacks.validate_host_config {
                validate(value).map_err(|text| Error::caused(Cause::Argument, text))?;
            }
        }
        db.set_callback_flags(DatabaseCallbacks::HOST_CONFIG_FLAG);
    } else if table == nt::PENDING_SHUTDOWN_TABLE {
        check_as(
            valid::<psibase::PendingShutdownRow>(value),
            Cause::Argument,
            "PendingShutdownRow has invalid format",
        )?;
        check_as(
            key == psio::to_key(&nt::pending_shutdown_key()).as_slice(),
            Cause::Argument,
            "PendingShutdownRow has incorrect key",
        )?;
        db.set_callback_flags(DatabaseCallbacks::SHUTDOWN_FLAG);
    } else if table == nt::TIMER_TABLE {
        if valid::<psibase::TimerRow>(value) {
            db.set_callback_flags(DatabaseCallbacks::RUN_QUEUE_FLAG);
        }
    } else if table == nt::SOCKET_IDENTITY_TABLE {
        // Whose a socket's requests are: taken from x-http's code only
        crate::usage_meter::check_socket_identity_writer(writer, writer_is_local)?;
        crate::usage_meter::apply_socket_identity(&tc.block_context, key, value)?;
        return Ok(false);
    } else if table == nt::ADMIN_SOCKET_TABLE {
        // A request said to be an admin's: taken from x-admin's code only
        apply_admin_socket(tc, writer, writer_is_local, key, value)?;
        return Ok(false);
    } else if table == nt::RUN_ORIGIN_TABLE {
        // A run posted for an account: taken from x-run's code only
        let meter = tc.block_context.system_context.usage.borrow().clone();
        crate::usage_meter::apply_run_origin(
            meter.as_deref(),
            db,
            writer,
            writer_is_local,
            key,
            value,
        )?;
        return Ok(false);
    } else {
        return Err(Error::caused(
            Cause::Argument,
            "Unrecognized key in nativeSession",
        ));
    }
    Ok(true)
}

/// The tables of `native` a service writes: the ones
/// [`verify_write_constrained`] has a check for. Every other table is the
/// node's alone (the rows of the commits to delta sets, 25 and 26, the
/// record of recent blocks, 30, and the event root, 33) or is not a
/// table of this database (31 is none: no code is bound to a shorter
/// name, doc/consensus/claims-build.md, H.4): a service neither puts nor
/// removes there.
/// The one row of the claim gas record (32) is put by a service and
/// removed by nobody ([`verify_remove_constrained`]); so is the status
/// row, which the node writes too. An account's row of
/// code entries (34) is put and removed by a service: an account with no
/// entry has no row.
fn service_written_native_table(table: nt::NativeTable) -> bool {
    table == nt::STATUS_TABLE
        || table == nt::CODE_TABLE
        || table == nt::CODE_BY_HASH_TABLE
        || table == nt::CONFIG_TABLE
        || table == nt::TRANSACTION_WASM_CONFIG_TABLE
        || table == nt::PROOF_WASM_CONFIG_TABLE
        || table == nt::NOTIFY_TABLE
        || table == nt::SCHEDULED_SNAPSHOT_TABLE
        || table == nt::INDEX_CONFIG_TABLE
        || table == nt::CLAIM_GAS_TABLE
        || table == nt::CODE_ENTRY_TABLE
}

/// `verifyRemoveConstrained`: the removal of a row of `native` (of a key
/// with no row nothing is asked, and nothing is removed). A table a service
/// does not write is refused as a put there is: the C++ node looked at the
/// code tables only, so a service holding a write handle to `native` could
/// remove a row the node alone writes
/// (doc/consensus/delta-set-attestation.md, section 9).
fn verify_remove_constrained(tc: &TransactionContext, key: &[u8], value: &[u8]) -> Result<()> {
    check_as(
        key.len() >= 2,
        Cause::Argument,
        "Unrecognized key in nativeConstrained",
    )?;
    let table = native_table_of(key);
    check_as(
        service_written_native_table(table),
        Cause::Argument,
        "Unrecognized key in nativeConstrained",
    )?;
    // The status row is the node's: it writes the row before any service
    // of a block runs and where the block ends, so a removal has no
    // meaning; and a put is held to the row before it
    // (`verify_status_change`), which a removal would take away. (The
    // row is the one at the status key. No put makes a row at another key
    // of its table, `verify_status_row`; of such a key nothing more is
    // asked here than before.)
    check_as(
        key != psio::to_key(&nt::status_key()).as_slice(),
        Cause::Argument,
        crate::header_validation::STATUS_ROW_NOT_REMOVED,
    )?;
    // A chain that has set its pair does not fall back to the default
    // record (doc/consensus/claims-build.md, 4.2).
    check_as(
        table != nt::CLAIM_GAS_TABLE,
        Cause::Argument,
        CLAIM_GAS_ROW_REMOVED,
    )?;
    if table == nt::CODE_TABLE {
        verify_remove_code_row(tc, value)?;
    } else if table == nt::CODE_BY_HASH_TABLE {
        verify_remove_code_by_hash_row(tc, value);
    }
    Ok(())
}

// ── Helpers ─────────────────────────────────────────────────────────────────

impl NativeFunctions {
    /// C++ `clearResult`.
    fn clear_result(&mut self) -> u32 {
        self.result_key.clear();
        self.result_value.clear();
        u32::MAX
    }
    /// C++ `setResult(vector)`.
    fn set_result(&mut self, result: Vec<u8>) -> u32 {
        self.result_key.clear();
        self.result_value = result;
        self.result_value.len() as u32
    }
    fn tc(&self) -> Rc<TransactionContext> {
        self.transaction_context
            .upgrade()
            .expect("a service runs inside its transaction context")
    }
    fn current_act(&mut self) -> &mut ActionContext {
        self.act_stack
            .last_mut()
            .expect("a host function is called from an action")
    }
    fn is_privileged(&self) -> bool {
        self.code.flags & CodeRow::IS_PRIVILEGED != 0
    }
    fn is_local(&self) -> bool {
        self.code.flags & IS_LOCAL != 0
    }

    /// Fails, with the node's cause, if the transaction is aborting.
    fn told(&self) -> Result<()> {
        match self.transaction_context.upgrade() {
            Some(tc) => tc.fail_if_told(),
            None => Ok(()),
        }
    }

    /// C++ `NativeFunctions::abortMessage`: the error a service's abort is.
    fn abort(&self, tc: &TransactionContext, text: &[u8]) -> Error {
        // The service's bytes as they are: nothing is put before them
        // (host-api.md, section 4). Who it was is in the action's trace.
        // The first `MAX_ABORT_BYTES` of them: the node keeps no more of
        // an abort anywhere, and refuses none for its length.
        let text = &text[..text.len().min(MAX_ABORT_BYTES)];
        let message = String::from_utf8_lossy(text).into_owned();
        // For the call that reached this service (NativeFunctions::call)
        tc.service_abort.set(true);
        *tc.abort_error.borrow_mut() = text.to_vec();
        let mut first = tc.first_abort.borrow_mut();
        if first.is_none() {
            *first = Some(message.clone());
        }
        // A caller replacing the error of a service below it: a developer
        // (the node traces) still sees where it began, in a run that
        // keeps no trace as in any other.
        if tc.aborting.get() && tc.origin_shown {
            return Error::msg(first.clone().expect("set above"));
        }
        Error::msg(message)
    }
}

/// `getSequence`: the largest count of a block under one root (24 bits).
pub const MAX_SEQUENCE_COUNT: u32 = (1 << 24) - 1;

/// `getSequence`: how many numbers one execution may take (a transaction,
/// a trial run of one, an index request): its share. The count of a block
/// is everybody's, and a call costs its caller a host call: without a
/// share one transaction took every number of its block in a sixth of a
/// second, and every later transaction of that block failed
/// (gofractally/psibase#2655). The call past the share fails the caller's
/// own execution. To use up a block's 2^24 numbers now takes
/// 2^24 / 1024 = 16,384 executions in that block.
pub const SEQUENCE_SHARE: u32 = 1024;

/// `getSequence`: a block's time in whole seconds (rounded down), the
/// high half of the numbers made in it.
pub fn sequence_seconds(time: psibase::BlockTime) -> u32 {
    time.ticks()
}

fn tc_of(cx: &HostContext<'_, NativeFunctions>) -> Rc<TransactionContext> {
    cx.host().tc()
}

fn db_mode_of(tc: &TransactionContext) -> DbMode {
    tc.db_mode.get()
}

/// Runs `f`, which calls into services, while this host function is
/// suspended. The calling instance is borrowed by the engine for as long as
/// its wasm is on the stack, so a call back into it cannot go through the
/// instance: it goes through this host function's context, which the
/// execution context is told about for the duration (C++: the instance is
/// simply entered again).
fn nested<R>(cx: &mut HostContext<'_, NativeFunctions>, f: impl FnOnce() -> R) -> R {
    let ec = cx
        .host()
        .execution_context
        .upgrade()
        .expect("a service runs inside its execution context");
    // The lifetime of the context is erased for the cell; the pointer is
    // only used while this call is on the stack (ExecutionContext::run).
    let pointer: *mut HostContext<'static, NativeFunctions> =
        (cx as *mut HostContext<'_, NativeFunctions>).cast();
    let previous = ec.active.replace(pointer);
    let result = f();
    ec.active.set(previous);
    result
}

/// A read through an open handle: the run mode is asked again, as it is
/// now (gofractally/psibase#2416, see `check_db_access`).
#[inline]
fn check_handle_read(bucket: &Bucket, db_mode: &DbMode) -> Result<()> {
    check_db_access(Some(bucket.db), true, false, db_mode)
        .map_err(|text| Error::caused(Cause::Refused, text))
}

/// The table of failed events of an `events` database is the node's: it
/// says what the block's record says, whatever a service would have it say.
fn check_not_failed_events_table(db: DbId, key: &[u8]) -> Result<()> {
    check_as(
        db.events_thread().is_none()
            || !key.starts_with(&psio::to_key(&nt::failed_index_event_prefix())),
        Cause::Argument,
        "the table of failed events is written by the node only",
    )
}

/// Whether a row is one of the table of failed events that is erased for
/// the block this read is made in: more than
/// `psibase::FAILED_INDEX_EVENT_LIFETIME` after its own block. No read
/// returns it, whether or not this node still stores it, so every node
/// reads the same.
fn erased_failed_event(tc: &TransactionContext, db: DbId, key: &[u8], value: &[u8]) -> bool {
    db.events_thread().is_some()
        && key.starts_with(&psio::to_key(&nt::failed_index_event_prefix()))
        && psio::from_pssz::<nt::FailedIndexEventRow>(value)
            .is_ok_and(|row| row.is_erased(tc.block_context.current.borrow().header.time))
}

/// `kvGreaterEqual`, past the erased rows of the table of failed events.
fn greater_equal_not_erased(
    tc: &TransactionContext,
    db: DbId,
    key: &[u8],
    match_size: usize,
) -> Result<Option<KvResult>> {
    let mut result = tc
        .block_context
        .db
        .kv_greater_equal_raw(db, key, match_size)?;
    while let Some(found) = &result {
        if !erased_failed_event(tc, db, &found.key, &found.value) {
            break;
        }
        // The next key after it
        let mut next = found.key.clone();
        next.push(0);
        result = tc
            .block_context
            .db
            .kv_greater_equal_raw(db, &next, match_size)?;
    }
    Ok(result)
}

/// A row found from above (`kvLessThan`, `kvMax`). The table is in the
/// order of its blocks, so with an erased row every row of the table below
/// it is erased: what is found is the last row below the table.
fn below_erased(
    tc: &TransactionContext,
    db: DbId,
    result: Option<KvResult>,
    match_size: usize,
) -> Result<Option<KvResult>> {
    match &result {
        Some(found) if erased_failed_event(tc, db, &found.key, &found.value) => {
            let table = psio::to_key(&nt::failed_index_event_prefix());
            if match_size > table.len() {
                // What was asked for is within the table
                return Ok(None);
            }
            Ok(tc
                .block_context
                .db
                .kv_less_than_raw(db, &table, match_size)?)
        }
        _ => Ok(result),
    }
}

/// A write through an open handle (gofractally/psibase#2416).
#[inline]
fn check_handle_write(bucket: &Bucket, db_mode: &DbMode) -> Result<()> {
    check_db_access(Some(bucket.db), false, true, db_mode)
        .map_err(|text| Error::caused(Cause::Refused, text))
}

fn refuse_open(refused: OpenRefused) -> Error {
    match refused {
        // (the node's refusal: it returns to no service)
        // (a number that is no mode is the argument's content)
        OpenRefused::Abort(text @ "invalid mode") => Error::caused(Cause::Argument, text),
        OpenRefused::Abort(text) => Error::caused(Cause::Refused, text),
        OpenRefused::Fail(text) => Error::caused(Cause::Refused, text),
    }
}

/// Makes the call and leaves its answer as the caller's result: the
/// callee's return value, or, where this answers `true`, the bytes of the
/// callee's abort. Which of the two it is, is said here and by nothing
/// else: no size and no sign of a number decides it.
fn call_impl(
    cx: &mut HostContext<'_, NativeFunctions>,
    tc: &Rc<TransactionContext>,
    act: Action,
    flags_raw: u64,
) -> Result<bool> {
    // (An index service does not come here: its `call` is refused before
    // it is looked at, whatever it names: `enter`, by `index_gas::RULES`.)
    if db_mode_of(tc).verify_by_hash() {
        // Said before the node looks at the call (what ends the run
        // before this line leaves no run to remember). The token of a
        // run that made a call is of another form than that of a run
        // that made none: where the run accepted it commits to the codes
        // the run called and to the limit of open calls
        // (`claim_memory::calling_context`) and stands for the run on a
        // state that makes the same token again
        // (`BlockContext::remembered_run`); where it did not accept, the
        // token stands for no claim (`BlockContext::claim_run_context`).
        tc.verify_made_call.set(true);
    }
    let remaining_stack = cx.stack_remaining();
    check_as(
        remaining_stack >= psibase::VMOptions::STACK_USAGE_FOR_CALL,
        Cause::Stack,
        psizam::engine::STACK_OVERFLOW,
    )?;
    tc.remaining_stack
        .set(remaining_stack - psibase::VMOptions::STACK_USAGE_FOR_CALL);
    let _call_open = tc.enter_call()?;

    let (act, caller_flags) = {
        let host = cx.host_mut();
        if flags_raw == call_flags::RUN_MODE_RPC || flags_raw == call_flags::RUN_MODE_CALLBACK {
            let db_mode = db_mode_of(tc);
            check_as(
                db_mode.is_sync && !db_mode.is_subjective && db_mode.index.is_none(),
                Cause::Refused,
                "Can only change run mode in a transaction",
            )?;
        } else if flags_raw == call_flags::RUN_MODE_VERIFY {
            // A service has a claim checked (claims-build.md, 3.5): from a
            // transaction's run and from a node's own runs. Verify code of
            // either kind calls verify code with no flag.
            check_as(
                !db_mode_of(tc).verify_only,
                Cause::Refused,
                "Can only change run mode in a transaction",
            )?;
        } else if flags_raw != call_flags::NONE {
            return Err(Error::caused(
                Cause::Argument,
                format!("Invalid call flags: {flags_raw}"),
            ));
        }
        let mut caller_flags = host.code.flags;
        if act.sender != host.code.codeNum {
            check_as(
                host.is_privileged(),
                Cause::Refused,
                "service is not authorized to call as another sender",
            )?;
            caller_flags |= CALLER_SUDO;
        }
        (act, caller_flags)
    };

    // Runs the call. True if the called service itself aborted: the caller
    // is then told, with what the service passed to abortMessage. A callee
    // that only returned after something below it had aborted ends the run.
    let (trace, aborted) = {
        tc.service_abort.set(false);
        // THE GAS GOES WITH THE CALL (doc/consensus/claims-build.md, 4.4,
        // "The order of calls"): a run that is counted has one count,
        // across every code it enters. What the caller has left is what
        // the callee is given, from the first operator it runs, and what
        // the callee leaves is the caller's again, however the call ended
        // (a callee that used it all leaves the caller none).
        let counted = tc.fuel.get().is_some();
        if counted {
            tc.fuel.set(cx.fuel());
        }
        let (trace, outcome) = nested(cx, || {
            tc.exec_called_action_with_flags(caller_flags, act, flags_raw)
        });
        if let (true, Some(left)) = (counted, tc.fuel.get()) {
            cx.set_fuel(left);
        }
        let aborted = match outcome {
            Err(Error::Timeout) => Err(Error::Timeout),
            Err(error) => {
                // Only a service's own abort is given to its caller. A
                // limit, a trap or anything else the node decided ends the
                // transaction as it always did.
                if !tc.service_abort.get() || tc.block_context.deferral.borrow().is_some() {
                    Err(error)
                } else {
                    tc.service_abort.set(false);
                    // The abort of code a service had asked
                    // (claims-build.md, 3.5) is an answer: the caller is
                    // told and its run goes on. The code wrote nothing and
                    // its instances are gone. The abort of any other
                    // callee fails the transaction whatever the caller
                    // does next.
                    if flags_raw != call_flags::RUN_MODE_VERIFY {
                        tc.aborting.set(true);
                    }
                    Ok(true)
                }
            }
            // A service that was told of an abort must itself abort. One
            // that returns instead ends the transaction here, with the
            // node's cause: no caller above it runs again.
            Ok(()) => tc.fail_if_told().map(|()| false),
        };
        (trace, aborted)
    };

    let host = cx.host_mut();
    // The callee's return value is handed on; with a trace the trace keeps
    // a copy. The trace is in the tree whether or not the call failed (the
    // C++ pushes it before the call).
    let retval = if tc.tracing {
        let retval = trace.raw_retval.clone();
        host.current_act()
            .action_trace
            .inner_traces
            .push(psibase::InnerTrace {
                inner: psibase::InnerTraceEnum::ActionTrace(trace),
            });
        retval
    } else {
        trace.raw_retval
    };
    if aborted? {
        let error = if flags_raw == call_flags::RUN_MODE_VERIFY {
            // (an answer: nothing of it is kept for a later abort)
            std::mem::take(&mut *tc.abort_error.borrow_mut())
        } else {
            tc.abort_error.borrow().clone()
        };
        host.set_result(error);
        return Ok(true);
    }
    host.set_result(retval);
    Ok(false)
}

fn kv_put_impl(
    cx: &mut HostContext<'_, NativeFunctions>,
    tc: &Rc<TransactionContext>,
    handle: u32,
    key: Span,
    value: Span,
    write: bool,
) -> Result<()> {
    // `write` false: every check of the arguments is made and nothing is
    // written or counted (a put whose condition does not hold).
    // Nothing a caller does after an abort can last
    tc.fail_if_told()?;
    let db_mode = db_mode_of(tc);
    let database = tc.block_context.db.clone();
    let (bucket_db, full_key, value) = {
        let (memory, host) = cx.memory_and_host();
        let bucket = host.buckets.get(handle)?.clone();
        if !bucket.is_write() {
            return Err(Error::caused(
                Cause::Refused,
                format!("Cannot write to this db handle {bucket}"),
            ));
        }
        check_handle_write(&bucket, &db_mode)?;
        let key = memory
            .slice(key)
            .map_err(|e| Error::caused(Cause::Argument, e.to_string()))?;
        let value = memory
            .slice(value)
            .map_err(|e| Error::caused(Cause::Argument, e.to_string()))?;
        let full_key = bucket.key(key);
        let bucket_db = bucket.db;
        {
            let config = tc.config.borrow();
            check_as(
                full_key.len() <= config.maxKeySize as usize,
                Cause::Argument,
                "key is too big",
            )?;
            check_as(
                value.len() <= config.maxValueSize as usize,
                Cause::Argument,
                "value is too big",
            )?;
        }
        check_not_failed_events_table(bucket_db, &full_key)?;
        let w = get_db_write(bucket_db, &db_mode)
            .map_err(|text| Error::caused(Cause::Refused, text))?;
        if w.chargeable && !write {
            // The rows of native are held to their rules either way
            if w.refundable && bucket_db == DbId::Native {
                let existing = database.kv_get_raw(bucket_db, &full_key)?;
                verify_write_constrained(tc, &full_key, value, existing.as_deref())?;
            }
        } else if w.chargeable {
            // Storage billing (doc/consensus/storage-billing.md): the two
            // counters of the database only grow, by what the row costs:
            // a fixed function of the two lengths, the same on every chain.
            if w.refundable {
                let existing = database.kv_get_raw(bucket_db, &full_key)?;
                // nativeConstrained is both refundable and chargeable: its
                // rows are held to their rules before they are counted
                // (a row of stored code is counted by what it states).
                if bucket_db == DbId::Native {
                    verify_write_constrained(tc, &full_key, value, existing.as_deref())?;
                    admit_stored_code(tc, &full_key, value, false)?;
                }
                let (added, removed) =
                    counted_change(bucket_db, &full_key, existing.as_deref(), Some(value));
                let mut usage = tc.storage_usage.get();
                usage.objectiveAdded += added;
                usage.objectiveRemoved += removed;
                tc.storage_usage.set(usage);
            } else {
                // The write-only database: a row there is never read back
                // by the node, so every put is billed as a new row.
                let cost = psibase::storage_cost(full_key.len() as u64, value.len() as u64);
                let mut usage = tc.storage_usage.get();
                usage.writeOnlyAdded += cost;
                tc.storage_usage.set(usage);
            }
        } else if bucket_db == DbId::NativeSubjective {
            verify_write_subjective(
                &database,
                host.code.codeNum,
                host.is_local(),
                &full_key,
                value,
            )?;
            if write {
                admit_stored_code(tc, &full_key, value, true)?;
                crate::usage_meter::note_run_posted(&tc.block_context, &full_key);
            }
        } else if write
            && bucket_db == DbId::NativeSession
            && !verify_write_session(tc, host.code.codeNum, host.is_local(), &full_key, value)?
        {
            return Ok(());
        }
        (bucket_db, full_key, value.to_vec())
    };
    if write {
        database.kv_put_raw(bucket_db, &full_key, &value)?;
        if bucket_db == DbId::Native {
            check_claimed_code_stays(tc, &full_key)?;
        }
    }
    Ok(())
}

fn kv_remove_impl(
    cx: &mut HostContext<'_, NativeFunctions>,
    tc: &Rc<TransactionContext>,
    handle: u32,
    key: Span,
) -> Result<()> {
    let full_key = {
        let (memory, host) = cx.memory_and_host();
        let bucket = host.buckets.get(handle)?;
        let key = memory
            .slice(key)
            .map_err(|e| Error::caused(Cause::Argument, e.to_string()))?;
        bucket.key(key)
    };
    kv_remove_key(cx, tc, handle, &full_key)
}

/// `kvRemove` of a key of the handle, given whole (with the handle's
/// prefix): what `kvRemoveRange` is defined as, row by row.
fn kv_remove_key(
    cx: &mut HostContext<'_, NativeFunctions>,
    tc: &Rc<TransactionContext>,
    handle: u32,
    full_key: &[u8],
) -> Result<()> {
    tc.fail_if_told()?;
    let db_mode = db_mode_of(tc);
    let database = tc.block_context.db.clone();
    let bucket_db = {
        let host = cx.host_mut();
        let bucket = host.buckets.get(handle)?.clone();
        if !bucket.is_write() {
            return Err(Error::caused(
                Cause::Refused,
                format!("Cannot write to this db handle {bucket}"),
            ));
        }
        check_handle_write(&bucket, &db_mode)?;
        let bucket_db = bucket.db;
        check_not_failed_events_table(bucket_db, full_key)?;
        let w = get_db_write(bucket_db, &db_mode)
            .map_err(|text| Error::caused(Cause::Refused, text))?;
        if w.refundable {
            if let Some(existing) = database.kv_get_raw(bucket_db, full_key)? {
                // (refused before it is counted)
                if bucket_db == DbId::Native {
                    verify_remove_constrained(tc, full_key, &existing)?;
                }
                // (a row of stored code is not counted as removed)
                let (_, removed) = counted_change(bucket_db, full_key, Some(&existing), None);
                let mut usage = tc.storage_usage.get();
                usage.objectiveRemoved += removed;
                tc.storage_usage.set(usage);
            }
        }
        if bucket_db == DbId::NativeSubjective {
            verify_remove_subjective(&database, host.code.codeNum, host.is_local(), full_key)?;
        }
        bucket_db
    };
    if bucket_db == DbId::NativeSubjective {
        crate::usage_meter::note_run_removed(&tc.block_context, full_key);
    }
    database.kv_remove_raw(bucket_db, full_key)?;
    if bucket_db == DbId::Native {
        check_claimed_code_stays(tc, full_key)?;
    }
    Ok(())
}

/// The most rows one `kvRemoveRange` removes.
const MAX_REMOVE_ROWS: u32 = 1024;

/// The range of a scan or of a range removal, as keys of the database:
/// `[low, high)`, an empty `high` being no bound, walked from the bottom
/// or from the top.
struct ScanRange {
    low: Vec<u8>,
    high: Vec<u8>,
    reverse: bool,
}

/// `kvScan`'s and `kvRemoveRange`'s range, from their arguments
/// (`doc/consensus/host-api.md`, section 2): relative to the handle's
/// prefix; an empty `upper` is the end of the handle's own keys; a flag
/// that excludes `lower` or includes `upper` is one zero byte on the
/// node's own copy of the bound. The handle must be one the service reads.
fn scan_range(
    cx: &mut HostContext<'_, NativeFunctions>,
    tc: &Rc<TransactionContext>,
    handle: u32,
    lower: Span,
    upper: Span,
    flags: u32,
) -> Result<(ScanRange, Bucket)> {
    const REVERSE: u32 = 1;
    const LOWER_EXCLUDED: u32 = 2;
    const UPPER_INCLUDED: u32 = 4;
    check_as(
        flags & !(REVERSE | LOWER_EXCLUDED | UPPER_INCLUDED) == 0,
        Cause::Argument,
        "unknown flags of a range",
    )?;
    let (memory, host) = cx.memory_and_host();
    let bucket = host.buckets.get(handle)?.clone();
    if !bucket.is_read() {
        return Err(Error::caused(
            Cause::Refused,
            format!("Cannot read from this db handle {bucket}"),
        ));
    }
    check_handle_read(&bucket, &db_mode_of(tc))?;
    let lower = memory
        .slice(lower)
        .map_err(|e| Error::caused(Cause::Argument, e.to_string()))?;
    let upper = memory
        .slice(upper)
        .map_err(|e| Error::caused(Cause::Argument, e.to_string()))?;
    let max_key = tc.config.borrow().maxKeySize as usize;
    check_as(
        bucket.prefix.len() + lower.len().max(upper.len()) <= max_key,
        Cause::Argument,
        "key is too big",
    )?;
    let mut low = bucket.key(lower);
    if flags & LOWER_EXCLUDED != 0 {
        low.push(0);
    }
    let high = if upper.is_empty() {
        psinode_storage::prefix_end(&bucket.prefix)
    } else {
        let mut high = bucket.key(upper);
        if flags & UPPER_INCLUDED != 0 {
            high.push(0);
        }
        high
    };
    Ok((
        ScanRange {
            low,
            high,
            reverse: flags & REVERSE != 0,
        },
        bucket,
    ))
}

/// Gives `row` each row of the range in the range's order, until it says
/// to stop. Every step is one bounded search of the store: its bound is
/// the longest prefix the two ends share, which holds the whole range.
fn walk(
    tc: &Rc<TransactionContext>,
    bucket: &Bucket,
    mut range: ScanRange,
    mut row: impl FnMut(KvResult) -> Result<bool>,
) -> Result<()> {
    let db = bucket.db;
    let database = &tc.block_context.db;
    loop {
        let bounded = !range.high.is_empty();
        if bounded && range.low >= range.high {
            return Ok(());
        }
        // A run that is out of time ends here as it would in wasm
        if tc.timed_out() {
            return Err(Error::Timeout);
        }
        let shared = if bounded {
            range
                .low
                .iter()
                .zip(&range.high)
                .take_while(|(a, b)| a == b)
                .count()
        } else {
            0
        };
        let found = if !range.reverse {
            greater_equal_not_erased(tc, db, &range.low, shared)?
        } else {
            let found = if bounded {
                database.kv_less_than_raw(db, &range.high, shared)?
            } else {
                database.kv_max_raw(db, &[])?
            };
            below_erased(tc, db, found, shared)?
        };
        let Some(found) = found else {
            return Ok(());
        };
        if !range.reverse {
            if bounded && found.key >= range.high {
                return Ok(());
            }
            range.low.clone_from(&found.key);
            range.low.push(0);
        } else {
            if found.key < range.low {
                return Ok(());
            }
            if found.key.is_empty() {
                // Nothing is below the empty key
                return row(found).map(|_| ());
            }
            range.high.clone_from(&found.key);
        }
        if !row(found)? {
            return Ok(());
        }
    }
}

/// The preconditions shared by the socket functions.
fn check_sockets(host: &NativeFunctions, db_mode: &DbMode, action: &str) -> Result<()> {
    check_as(
        db_mode.is_subjective,
        Cause::Refused,
        "Sockets are only available during subjective execution",
    )?;
    let refused = format!("Service is not allowed to {action}");
    check_as(host.is_privileged(), Cause::Refused, &refused)?;
    check_as(host.is_local(), Cause::Refused, &refused)
}

/// The text verify code is refused the three section calls with.
pub const NO_SECTIONS_IN_VERIFY: &str =
    "subjective sections are disabled during proof verification";

/// Verify code, of either kind, opens, commits and aborts no section of the
/// node's own data: what it decides hangs on its arguments and on the code
/// it calls (claims-build.md, 3.2). It could open no database of them in
/// any case; the calls themselves touch the node's state, so they are
/// refused outright.
fn no_sections_in_verify(tc: &TransactionContext) -> Result<()> {
    check_as(
        !db_mode_of(tc).verify_only,
        Cause::Refused,
        NO_SECTIONS_IN_VERIFY,
    )
}

/// `filesOf`: the files of a node-local service.
fn files_of(host: &NativeFunctions, db_mode: &DbMode) -> Result<Rc<crate::file_store::FileStore>> {
    check_as(
        db_mode.is_subjective,
        Cause::Refused,
        "Files are only available during subjective execution",
    )?;
    check_as(
        host.is_local(),
        Cause::Refused,
        "Service is not allowed to keep files",
    )?;
    host.tc()
        .block_context
        .system_context
        .files
        .borrow()
        .clone()
        .ok_or_else(|| Error::caused(Cause::Node, "This node has no file store"))
}

/// `indexerOf`: the indexer the calling service runs for, if this is the
/// context the indexer's service runs in (`event_indexer.rs`).
fn indexer_of(host: &NativeFunctions) -> Result<Rc<crate::event_indexer::IndexerPort>> {
    check_as(
        host.is_privileged(),
        Cause::Refused,
        "Service is not allowed to index events",
    )?;
    check_as(
        host.is_local(),
        Cause::Refused,
        "Service is not allowed to index events",
    )?;
    host.tc()
        .block_context
        .system_context
        .indexer_port
        .borrow()
        .clone()
        .ok_or_else(|| {
            Error::caused(
                Cause::Refused,
                "Events are indexed on the indexer's thread only",
            )
        })
}

fn random_bytes(dest: &mut [u8]) -> Result<()> {
    use rand_core::RngCore;
    rand_core::OsRng
        .try_fill_bytes(dest)
        .map_err(|e| Error::caused(Cause::Node, format!("getRandom: {e}")))
}

// ── The host functions ──────────────────────────────────────────────────────

impl Host for NativeFunctions {
    #[inline]
    fn enter(cx: &mut HostContext<'_, Self>, name: &'static str) -> HostResult<()> {
        // A CALL TO THE NODE BY VERIFY CODE THAT IS COUNTED is paid before
        // the call is looked at: also one the node then refuses. Not an
        // abort, which ends the run. Before it, the pages the instance
        // grew by since it last paid (4.1, "Memory").
        if cx.host().claim_gas && name != "abortMessage" {
            claim_grown(cx)?;
            claim_charge(cx, psizam::engine::claim_draws::CALL)?;
        }
        // Before any gas rule: while the instance makes room for a host
        // call's answer it makes no host call but an abort
        if cx.host().in_alloc && name != "abortMessage" {
            return Err(Error::caused(
                Cause::Refused,
                format!("{name} was called while psibase_alloc runs"),
            )
            .into());
        }
        // A service that was told of an abort says what it tells its own
        // caller and nothing else: abortMessage, and events for the user
        // interface (emit_event refuses the other kinds).
        if name != "abortMessage" && name != "emitEvent" {
            cx.host().told()?;
        }
        if !cx.host().index_service {
            return Ok(());
        }
        match crate::index_gas::rule(name) {
            crate::index_gas::Rule::Refused => {
                let refused = if name == "call" {
                    "an index service cannot call another service".to_string()
                } else {
                    format!("an index service cannot call {name}")
                };
                Err(Error::caused(Cause::Refused, refused).into())
            }
            crate::index_gas::Rule::Charged(gas) => {
                check_as(cx.charge_gas(gas), Cause::Gas, "the event is out of gas")?;
                Ok(())
            }
        }
    }

    fn get_result(
        cx: &mut HostContext<'_, Self>,
        dest: u32,
        dest_size: i32,
        offset: u32,
    ) -> HostResult<i64> {
        let result = std::mem::take(&mut cx.host_mut().result_value);
        let answer = deliver(
            cx,
            from_offset(&result, offset),
            result.len(),
            dest,
            dest_size,
        );
        cx.host_mut().result_value = result;
        Ok(answer?)
    }

    fn write_console(cx: &mut HostContext<'_, Self>, text: Span) -> HostResult<()> {
        charge_copied(cx, text.len as usize)?;
        // Console output goes to the trace and nowhere else
        if !tc_of(cx).tracing {
            return Ok(());
        }
        let (memory, host) = cx.memory_and_host();
        let text = memory.slice(text)?;
        let inner_traces = &mut host.current_act().action_trace.inner_traces;
        if !matches!(
            inner_traces.last(),
            Some(psibase::InnerTrace {
                inner: psibase::InnerTraceEnum::ConsoleTrace(_)
            })
        ) {
            inner_traces.push(psibase::InnerTrace {
                inner: psibase::InnerTraceEnum::ConsoleTrace(psibase::ConsoleTrace {
                    console: psio::pssz::RawString::new(),
                }),
            });
        }
        if let Some(psibase::InnerTrace {
            inner: psibase::InnerTraceEnum::ConsoleTrace(console),
        }) = inner_traces.last_mut()
        {
            console.console.0.extend_from_slice(text);
        }
        Ok(())
    }

    fn abort_message(cx: &mut HostContext<'_, Self>, text: Span) -> HostResult<()> {
        let tc = tc_of(cx);
        let (memory, host) = cx.memory_and_host();
        let text = memory.slice(text)?;
        Err(host.abort(&tc, text).into())
    }

    fn clock_time_get(cx: &mut HostContext<'_, Self>, id: u32, time: Ptr<u64>) -> HostResult<i32> {
        let tc = tc_of(cx);
        check_as(
            db_mode_of(&tc).is_subjective,
            Cause::Refused,
            "clockGetTime cannot be called in a deterministic context",
        )?;
        let (mut memory, host) = cx.memory_and_host();
        host.clear_result();
        let result: u64 = match id {
            // CLOCK_REALTIME
            0 => std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos() as u64),
            // CLOCK_MONOTONIC
            1 => crate::transaction_context::monotonic_nanos(),
            // CLOCK_PROCESS_CPUTIME_ID or CLOCK_THREAD_CPUTIME_ID
            2 | 3 => tc.get_billable_time().as_nanos() as u64,
            _ => return Ok(WASI_ERRNO_INVAL),
        };
        memory.write_u64(time, result)?;
        Ok(0)
    }

    fn get_random(cx: &mut HostContext<'_, Self>, dest: Span) -> HostResult<()> {
        let tc = tc_of(cx);
        check_as(
            db_mode_of(&tc).is_subjective,
            Cause::Refused,
            "getRandom cannot be called in a deterministic context",
        )?;
        if dest.len != 0 {
            let mut memory = cx.memory();
            random_bytes(memory.slice_mut(dest)?)?;
        }
        Ok(())
    }

    fn set_max_cpu_time(cx: &mut HostContext<'_, Self>, nanoseconds: u64) -> HostResult<()> {
        let tc = tc_of(cx);
        let host = cx.host_mut();
        check_as(
            host.is_privileged(),
            Cause::Refused,
            "setMaxCpuTime requires privileges",
        )?;
        host.clear_result();
        // Only a producer limits CPU time (and a callback or a query: their
        // block contexts are producing ones). A node that applies a block
        // applies no limit. The exact value is not visible to wasm and does
        // not affect consensus.
        if tc.block_context.is_producing.get() {
            let limit = std::time::Duration::from_nanos(nanoseconds);
            // (kept to be read whether or not it ends the run: a tester's
            // chain ends no run at it unless its test asks)
            tc.block_context.armed_run_limit.set(Some(limit));
            if tc.block_context.system_context.cut_runs.get() {
                tc.set_watchdog(limit);
            }
        }
        Ok(())
    }

    fn call(
        cx: &mut HostContext<'_, Self>,
        sender: u64,
        service: u64,
        method: u64,
        args: Span,
        flags: u64,
        dest: u32,
        dest_size: i32,
    ) -> HostResult<i64> {
        let tc = tc_of(cx);
        charge_copied(cx, args.len as usize)?;
        // The arguments are read out of the caller's memory before
        // anything runs
        let act = Action {
            sender: psibase::AccountNumber::new(sender),
            service: psibase::AccountNumber::new(service),
            method: psibase::MethodNumber::new(method),
            rawData: cx.memory().slice(args)?.to_vec().into(),
        };
        let saved = tc.remaining_stack.get();
        let aborted = call_impl(cx, &tc, act, flags);
        tc.remaining_stack.set(saved);
        // What `call_impl` left as the result is the return value, or the
        // bytes of an abort where it says so. It stays the result for
        // `getResult` (what did not fit). An abort is answered as
        // -size(error) - 1: negative says this is the error and not the
        // result, and an empty error (-1) is not an empty result (0).
        let aborted = aborted?;
        let value = std::mem::take(&mut cx.host_mut().result_value);
        let answer = deliver(cx, &value, value.len(), dest, dest_size);
        cx.host_mut().result_value = value;
        let answer = answer?;
        Ok(if !aborted {
            answer
        } else if dest_size > 0 {
            -answer - 1
        } else {
            // The alloc form: `-size - 1` above the pointer
            ((-(answer >> 32) - 1) << 32) | (answer & 0xffff_ffff)
        })
    }

    fn set_retval(cx: &mut HostContext<'_, Self>, data: Span) -> HostResult<()> {
        charge_copied(cx, data.len as usize)?;
        let (memory, host) = cx.memory_and_host();
        let data = memory.slice(data)?;
        host.current_act().action_trace.raw_retval = data.to_vec();
        host.clear_result();
        Ok(())
    }

    fn kv_open(
        cx: &mut HostContext<'_, Self>,
        db: u32,
        prefix: Span,
        mode: u32,
    ) -> HostResult<u32> {
        charge_bytes(cx, prefix.len as usize)?;
        let tc = tc_of(cx);
        let (memory, host) = cx.memory_and_host();
        let prefix = memory.slice(prefix)?;
        check_as(
            prefix.len() <= tc.config.borrow().maxKeySize as usize,
            Cause::Argument,
            "key is too big",
        )?;
        let db = check_open(
            db,
            mode,
            &db_mode_of(&tc),
            host.is_privileged(),
            host.is_local(),
        )
        .map_err(refuse_open)?;
        let mode = KvMode::from_u32(mode).expect("check_open accepted the mode");
        Ok(host
            .buckets
            .open(db, prefix.to_vec(), mode, WasmConfigRow::MAX_HANDLES)?)
    }

    fn kv_open_at(
        cx: &mut HostContext<'_, Self>,
        handle: u32,
        prefix: Span,
        mode: u32,
    ) -> HostResult<u32> {
        let tc = tc_of(cx);
        let (memory, host) = cx.memory_and_host();
        let prefix = memory.slice(prefix)?;
        let bucket = host.buckets.get(handle)?;
        let new_prefix = bucket.key(prefix);
        let db = bucket.db;
        check_as(
            new_prefix.len() <= tc.config.borrow().maxKeySize as usize,
            Cause::Argument,
            "key is too big",
        )?;
        check_as(
            (bucket.mode as u32) & mode == mode,
            Cause::Refused,
            "Cannot increase permissions",
        )?;
        // A subset of an open mode is 0..=3; 0 is refused by `open`.
        let mode = KvMode::from_u32(mode).unwrap_or(KvMode::None);
        Ok(host
            .buckets
            .open(db, new_prefix, mode, WasmConfigRow::MAX_HANDLES)?)
    }

    fn kv_close(cx: &mut HostContext<'_, Self>, handle: u32) -> HostResult<()> {
        Ok(cx.host_mut().buckets.close(handle)?)
    }

    fn export_handles(cx: &mut HostContext<'_, Self>, data: Span) -> HostResult<()> {
        let tc = tc_of(cx);
        // (an index service is refused this call before it is looked at)
        charge_copied(cx, data.len as usize)?;
        let (memory, host) = cx.memory_and_host();
        let data = memory.slice(data)?;
        check_as(
            strict::<Vec<u32>>(data),
            Cause::Argument,
            "Expected list of handles",
        )?;
        let handles: Vec<u32> = psio::from_pssz_trusted(data);
        check_as(
            handles.len() <= WasmConfigRow::MAX_HANDLES as usize,
            Cause::Limit,
            "Too many handles exported",
        )?;
        let mut exported = tc.exported_handles.borrow_mut();
        exported.clear();
        exported.reserve(handles.len());
        for handle in handles {
            exported.push(host.buckets.get(handle)?.clone());
        }
        Ok(())
    }

    fn import_handles(
        cx: &mut HostContext<'_, Self>,
        dest: u32,
        dest_size: i32,
    ) -> HostResult<i64> {
        let tc = tc_of(cx);
        let host = cx.host_mut();
        let handles = host.buckets.add(
            &mut tc.imported_handles.borrow_mut(),
            WasmConfigRow::MAX_HANDLES,
        )?;
        let packed = psio::to_pssz(&handles);
        host.set_result(packed.clone());
        Ok(deliver(cx, &packed, packed.len(), dest, dest_size)?)
    }

    fn kv_put(
        cx: &mut HostContext<'_, Self>,
        handle: u32,
        key: Span,
        value: Span,
        flags: u32,
    ) -> HostResult<i64> {
        let tc = tc_of(cx);
        check_as(flags <= 2, Cause::Argument, "kvPut: unknown flags")?;
        charge_bytes(cx, key.len as usize + value.len as usize)?;
        // What was there, where the service may know: through a handle it
        // can read, of a database that reads the same on every node.
        let was = {
            let (memory, host) = cx.memory_and_host();
            let bucket = host.buckets.get(handle)?;
            let readable = bucket.is_read() && check_handle_read(bucket, &db_mode_of(&tc)).is_ok();
            if readable {
                let full_key = bucket.key(memory.slice(key)?);
                let existing = tc
                    .block_context
                    .db
                    .kv_get_raw(bucket.db, &full_key)?
                    .filter(|value| !erased_failed_event(&tc, bucket.db, &full_key, value));
                Some(existing.map_or(-1, |value| value.len() as i64))
            } else {
                None
            }
        };
        let Some(was) = was else {
            check_as(
                flags == 0,
                Cause::Refused,
                "kvPut: a database that is not read takes no condition",
            )?;
            kv_put_impl(cx, &tc, handle, key, value, true)?;
            return Ok(-2);
        };
        let write = match flags {
            1 => was < 0,
            2 => was >= 0,
            _ => true,
        };
        // Every check is made whether or not the row is written
        kv_put_impl(cx, &tc, handle, key, value, write)?;
        Ok(was)
    }

    fn kv_remove(cx: &mut HostContext<'_, Self>, handle: u32, key: Span) -> HostResult<()> {
        let tc = tc_of(cx);
        charge_bytes(cx, key.len as usize)?;
        Ok(kv_remove_impl(cx, &tc, handle, key)?)
    }

    fn kv_remove_range(
        cx: &mut HostContext<'_, Self>,
        handle: u32,
        lower: Span,
        upper: Span,
        flags: u32,
        max_rows: u32,
    ) -> HostResult<i64> {
        let tc = tc_of(cx);
        check_as(
            max_rows != 0,
            Cause::Argument,
            "kvRemoveRange: maxRows is 0",
        )?;
        let max_rows = max_rows.min(MAX_REMOVE_ROWS) as usize;
        charge_bytes(cx, lower.len as usize + upper.len as usize)?;
        let (range, bucket) = scan_range(cx, &tc, handle, lower, upper, flags)?;
        // The rows a scan of the range returns, in its order: the keys
        // first, then each removed as `kvRemove` removes it.
        let mut keys: Vec<Vec<u8>> = Vec::new();
        let mut more = false;
        walk(&tc, &bucket, range, |row| {
            keys.push(row.key);
            // `more` when maxRows stopped it, without looking further
            more = keys.len() == max_rows;
            Ok(!more)
        })?;
        for key in &keys {
            if cx.host().index_service {
                check_as(
                    cx.charge_gas(crate::index_gas::REMOVE_ROW),
                    Cause::Gas,
                    "the event is out of gas",
                )?;
            }
            charge_bytes(cx, key.len() - bucket.prefix.len())?;
            kv_remove_key(cx, &tc, handle, key)?;
        }
        Ok((i64::from(more) << 32) | keys.len() as i64)
    }

    fn kv_get(
        cx: &mut HostContext<'_, Self>,
        handle: u32,
        key: Span,
        dest: u32,
        dest_size: i32,
        offset: u32,
    ) -> HostResult<i64> {
        let tc = tc_of(cx);
        charge_bytes(cx, key.len as usize)?;
        let value = {
            let (memory, host) = cx.memory_and_host();
            let bucket = host.buckets.get(handle)?;
            if !bucket.is_read() {
                return Err(Error::caused(
                    Cause::Refused,
                    format!("Cannot read from this db handle {bucket}"),
                )
                .into());
            }
            check_handle_read(bucket, &db_mode_of(&tc))?;
            let full_key = bucket.key(memory.slice(key)?);
            check_as(
                full_key.len() <= tc.config.borrow().maxKeySize as usize,
                Cause::Argument,
                "key is too big",
            )?;
            tc.block_context
                .db
                .kv_get_raw(bucket.db, &full_key)?
                .filter(|value| !erased_failed_event(&tc, bucket.db, &full_key, value))
        };
        let Some(value) = value else {
            return Ok(-1);
        };
        Ok(deliver(
            cx,
            from_offset(&value, offset),
            value.len(),
            dest,
            dest_size,
        )?)
    }

    fn kv_scan(
        cx: &mut HostContext<'_, Self>,
        handle: u32,
        lower: Span,
        upper: Span,
        flags: u32,
        dest: u32,
        dest_size: i32,
        max_rows: u32,
        max_value: u32,
    ) -> HostResult<i64> {
        use psio::pssz::BoundedList;
        let tc = tc_of(cx);
        check_as(max_rows != 0, Cause::Argument, "kvScan: maxRows is 0")?;
        let max_rows = (max_rows as usize).min(psibase::MAX_SCAN_ROWS);
        let room = (dest_size != 0).then_some(dest_size.unsigned_abs() as usize);
        check_as(
            room.is_none_or(|room| room >= psibase::SCAN_RESULT_FIXED),
            Cause::Argument,
            "kvScan: the destination holds no result",
        )?;
        charge_bytes(cx, lower.len as usize + upper.len as usize)?;
        let (range, bucket) = scan_range(cx, &tc, handle, lower, upper, flags)?;
        let prefix = bucket.prefix.len();
        let mut found = psibase::ScanResult::default();
        let mut size = psibase::SCAN_RESULT_FIXED;
        walk(&tc, &bucket, range, |mut row| {
            let copied = row.value.len().min(max_value as usize);
            let with = size
                + psibase::scan_row_size(
                    row.key.len() - prefix,
                    (max_value != 0).then_some(copied),
                );
            if room.is_some_and(|room| with > room) {
                // Whole rows as asked: this one is not returned in part
                found.more = true;
                found.need = with as u32;
                return Ok(false);
            }
            size = with;
            found.value_sizes.0.push(row.value.len() as u32);
            found.keys.0.push(BoundedList(row.key.split_off(prefix)));
            if max_value != 0 {
                row.value.truncate(copied);
                found.values.0.push(BoundedList(row.value));
            }
            // `more` when maxRows stopped it, without looking further
            found.more = found.keys.0.len() == max_rows;
            Ok(!found.more)
        })?;
        if cx.host().index_service {
            let rows = found.keys.0.len() as u64;
            check_as(
                cx.charge_gas(rows.saturating_mul(crate::index_gas::SCAN_ROW)),
                Cause::Gas,
                "the event is out of gas",
            )?;
        }
        let packed = psio::to_pssz(&found);
        debug_assert_eq!(packed.len(), size);
        Ok(deliver(cx, &packed, packed.len(), dest, dest_size)?)
    }

    /// Storage billing (gofractally/psibase#2437): what this execution's
    /// writes have added to and removed from the billed databases so far.
    fn kv_get_storage_usage(
        cx: &mut HostContext<'_, Self>,
        dest: u32,
        dest_size: i32,
    ) -> HostResult<i64> {
        let host = cx.host_mut();
        check_as(
            host.is_privileged(),
            Cause::Refused,
            "kvGetStorageUsage requires privileges",
        )?;
        let packed = psio::to_pssz(&host.tc().storage_usage.get());
        Ok(deliver(cx, &packed, packed.len(), dest, dest_size)?)
    }

    /// The accounts this execution has called so far in its own run mode
    /// (doc/consensus/service-count.md, "What a privileged service is
    /// told"): 8 bytes each, the lowest number first, by the destination
    /// rule. For a privileged service; code named by its hash has no flag
    /// and so is refused, and an index service is refused before this
    /// (`index_gas::RULES`).
    fn get_called_services(
        cx: &mut HostContext<'_, Self>,
        dest: u32,
        dest_size: i32,
    ) -> HostResult<i64> {
        let host = cx.host_mut();
        check_as(
            host.is_privileged(),
            Cause::Refused,
            "getCalledServices requires privileges",
        )?;
        let names = host.tc().called_services();
        Ok(deliver(cx, &names, names.len(), dest, dest_size)?)
    }

    fn checkout_subjective(cx: &mut HostContext<'_, Self>) -> HostResult<()> {
        let tc = tc_of(cx);
        no_sections_in_verify(&tc)?;
        // Who opens it, for the count of sections by service.
        tc.block_context
            .system_context
            .shared_database
            .note_section_service(cx.host().code.codeNum.value);
        Ok(tc.block_context.db.checkout_subjective()?)
    }

    fn commit_subjective(cx: &mut HostContext<'_, Self>) -> HostResult<bool> {
        let tc = tc_of(cx);
        no_sections_in_verify(&tc)?;
        Ok(match tc.block_context.system_context.sockets() {
            Some(sockets) => tc
                .block_context
                .db
                .commit_subjective_sockets(&sockets, &tc.owned_sockets)?,
            None => tc.block_context.db.commit_subjective()?,
        })
    }

    fn abort_subjective(cx: &mut HostContext<'_, Self>) -> HostResult<()> {
        let tc = tc_of(cx);
        no_sections_in_verify(&tc)?;
        Ok(tc.block_context.db.abort_subjective()?)
    }

    fn socket_open(cx: &mut HostContext<'_, Self>, args: Span) -> HostResult<i32> {
        let tc = tc_of(cx);
        let (memory, host) = cx.memory_and_host();
        check_sockets(host, &db_mode_of(&tc), "open sockets")?;
        type Args = (
            psibase::HttpRequest,
            Option<psibase::TLSInfo>,
            Option<psibase::SocketEndpoint>,
        );
        check_as(
            valid::<Args>(memory.slice(args)?),
            Cause::Argument,
            "Malformed arguments to socketOpen",
        )?;
        let bc = &tc.block_context;
        let callbacks = bc.system_context.shared_database.get_callbacks();
        let Some(socket_open) = callbacks.as_ref().and_then(|c| c.socket_open.as_ref()) else {
            return Ok(-WASI_ERRNO_NOSYS);
        };
        let (Some(sockets), Some(writer)) = (bc.system_context.sockets(), &bc.writer) else {
            return Ok(-WASI_ERRNO_NOSYS);
        };
        // The connector may keep the request: the bytes do not stay
        // borrowed from the caller's memory.
        let args = memory.slice(args)?.to_vec();
        let mut result = -1;
        let elsewhere = socket_open(&args, &mut |socket| {
            check_as(result == -1, Cause::Node, "socket already added")?;
            sockets.add(writer, socket, Some(&tc.owned_sockets), None)?;
            result = socket.base().id.get();
            Ok(())
        })?;
        if let Some(fd) = elsewhere {
            // Opened by the thread that keeps outgoing connections.
            check_as(result == -1, Cause::Node, "socket already added")?;
            result = fd;
        }
        check_as(
            result != -1,
            Cause::Node,
            "socketOpen failed to add a socket",
        )?;
        Ok(result)
    }

    fn socket_send(
        cx: &mut HostContext<'_, Self>,
        fd: i32,
        message: Span,
        flags: u32,
    ) -> HostResult<i32> {
        let tc = tc_of(cx);
        let db_mode = db_mode_of(&tc);
        check_sockets(cx.host(), &db_mode, "write to socket")?;
        check_as(
            db_mode.sockets,
            Cause::Refused,
            "Sockets disabled during speculative execution",
        )?;
        let bc = &tc.block_context;
        let (Some(sockets), Some(writer)) = (bc.system_context.sockets(), &bc.writer) else {
            return Err(Error::caused(Cause::Node, "this node has no sockets").into());
        };
        // The socket may answer through a service (nothing does today),
        // so the bytes do not stay borrowed from the caller's memory.
        let message = cx.memory().slice(message)?.to_vec();
        // The reply to an HTTP request says which block it was read at: the
        // head of this run, which is not the run that accepted the request
        // if the reply was deferred (gofractally/psibase#2357).
        let head = || bc.head_stamp();
        Ok(sockets.send(writer, fd, &message, flags, Some(&head))?)
    }

    fn socket_set_flags(
        cx: &mut HostContext<'_, Self>,
        fd: i32,
        mask: u32,
        value: u32,
    ) -> HostResult<i32> {
        let tc = tc_of(cx);
        let db_mode = db_mode_of(&tc);
        check_sockets(cx.host(), &db_mode, "write to socket")?;
        check_as(
            db_mode.sockets,
            Cause::Refused,
            "Sockets disabled during speculative execution",
        )?;
        let bc = &tc.block_context;
        let Some(sockets) = bc.system_context.sockets() else {
            return Err(Error::caused(Cause::Node, "this node has no sockets").into());
        };
        Ok(bc
            .db
            .socket_set_flags(fd, mask, value, &sockets, &tc.owned_sockets)?)
    }

    fn read_file(
        cx: &mut HostContext<'_, Self>,
        path: Span,
        dest: u32,
        dest_size: i32,
    ) -> HostResult<i64> {
        let tc = tc_of(cx);
        check_as(
            db_mode_of(&tc).is_subjective,
            Cause::Refused,
            "Files are only available during subjective execution",
        )?;
        check_as(
            cx.host().is_privileged(),
            Cause::Refused,
            "Service is not allowed to read files",
        )?;
        check_as(
            cx.host().is_local(),
            Cause::Refused,
            "Service is not allowed to read files",
        )?;
        let path = cx.memory().slice(path)?.to_vec();
        // The mounts of the node (`mount.rs`, `psinode/MOUNTS.md`). Every
        // way of not reading the file is the same -1 to the service, as in
        // the C++; why is not said, to the service or in the log.
        let content = crate::mount::installed().and_then(|mounts| mounts.read(&path).ok());
        let Some(content) = content else {
            return Ok(-1);
        };
        let answer = deliver(cx, &content, content.len(), dest, dest_size);
        // (what did not fit is `getResult`'s)
        cx.host_mut().set_result(content);
        Ok(answer?)
    }

    fn emit_event(cx: &mut HostContext<'_, Self>, kind: u32, event: Span) -> HostResult<()> {
        // Everything a service can observe here is the same on every node:
        // the event is not looked at, and whether it is kept is not visible.
        let tc = tc_of(cx);
        if kind != EVENT_KIND_UI {
            tc.fail_if_told()?;
        }
        check_as(
            kind < NUM_EVENT_KINDS,
            Cause::Argument,
            "unknown kind of event",
        )?;
        let db_mode = db_mode_of(&tc);
        check_as(
            !db_mode.is_subjective && db_mode.is_sync && db_mode.index.is_none(),
            Cause::Refused,
            "events can only be emitted by a transaction",
        )?;
        // By size alone: no well-formed event is larger
        check_as(
            event.len as usize <= MAX_UI_EVENT_SIZE,
            Cause::Argument,
            "event too large",
        )?;
        let (memory, host) = cx.memory_and_host();
        let event = memory.slice(event)?;
        Ok(tc
            .block_context
            .emit_event(host.code.codeNum, kind, event, &tc.event_start)?)
    }

    fn index_event(
        cx: &mut HostContext<'_, Self>,
        gas: u64,
        thread: u32,
        service: u64,
        key: Span,
        value: Span,
        flags: u32,
    ) -> HostResult<u32> {
        // As `emitEvent`: nothing a service can observe here differs
        // between nodes. The number returned is the event's place among
        // the block's index requests.
        let tc = tc_of(cx);
        tc.fail_if_told()?;
        let db_mode = db_mode_of(&tc);
        check_as(
            !db_mode.is_subjective && db_mode.is_sync && db_mode.index.is_none(),
            Cause::Refused,
            "index requests can only be made by a transaction",
        )?;
        crate::index_threads::check_index_request(thread, gas, key.len, value.len, flags)?;
        // Both spans were held to the caller's memory when the arguments
        // were taken (`HostArg for Span`, as for every host function): the
        // value's for a tombstone too, whose value is not read
        // (index-refusal-vectors.txt, the `span` lines).
        let (memory, host) = cx.memory_and_host();
        let key = memory.slice(key)?;
        let value = if flags & 1 != 0 {
            None
        } else {
            Some(memory.slice(value)?)
        };
        Ok(tc.block_context.emit_index_event(
            host.code.codeNum,
            gas,
            thread,
            AccountNumber::new(service),
            key,
            value,
        )?)
    }

    fn index_gas_stated(cx: &mut HostContext<'_, Self>) -> HostResult<u64> {
        // The same on every node: it is what the transaction's own
        // `indexEvent` calls said. So it needs no subjective service in
        // between, unlike the CPU time.
        let tc = tc_of(cx);
        let db_mode = db_mode_of(&tc);
        check_as(
            !db_mode.is_subjective && db_mode.is_sync && db_mode.index.is_none(),
            Cause::Refused,
            "the gas of index requests is a transaction's",
        )?;
        check_as(
            cx.host().is_privileged(),
            Cause::Refused,
            "indexGasStated requires privileges",
        )?;
        Ok(tc.block_context.index_gas_stated.get())
    }

    fn get_sequence(cx: &mut HostContext<'_, Self>) -> HostResult<u64> {
        // The same on every node that applies the block: the block's
        // time and a count of the calls before this one, which every
        // node makes in the same order. Nothing is read or stored.
        let tc = tc_of(cx);
        tc.fail_if_told()?;
        let db_mode = db_mode_of(&tc);
        check_as(
            !db_mode.is_subjective && db_mode.is_sync,
            Cause::Refused,
            "getSequence can only be called by a transaction",
        )?;
        let taken = tc.sequence_taken.get();
        check_as(
            taken < SEQUENCE_SHARE,
            Cause::Refused,
            "getSequence: this transaction has no more sequence numbers",
        )?;
        let bc = &tc.block_context;
        let (seconds, root) = match bc.sequence_root.get() {
            Some(index) => index,
            None => (sequence_seconds(bc.current.borrow().header.time), 0),
        };
        let count = bc.sequence_count.get();
        check_as(
            count <= MAX_SEQUENCE_COUNT,
            Cause::Refused,
            "getSequence: the block has no more sequence numbers",
        )?;
        bc.sequence_count.set(count + 1);
        tc.sequence_taken.set(taken + 1);
        Ok((u64::from(seconds) << 32) | (u64::from(root) << 24) | u64::from(count))
    }

    /// Nothing a service can observe here differs between nodes. The value
    /// is hashed and not kept.
    fn merkle_set(
        cx: &mut HostContext<'_, Self>,
        key: Span,
        value: u32,
        value_len: u32,
    ) -> HostResult<()> {
        let tc = tc_of(cx);
        merkle_writes(&tc, 0)?;
        let (memory, host) = cx.memory_and_host();
        let path = psibase_provable::path(
            psibase_provable::Kind::Row,
            host.code.codeNum.value,
            memory.slice(key)?,
        );
        let db = &tc.block_context.db;
        let held = db.kv_get_raw(DbId::MerkleRows, &path)?.is_some();
        let mut usage = tc.storage_usage.get();
        if value_len == u32::MAX {
            db.kv_remove_raw(DbId::MerkleRows, &path)?;
            usage.objectiveRemoved += u64::from(held) * MERKLE_KEY_COST;
        } else {
            let value = memory.slice(Span {
                ptr: value,
                len: value_len,
            })?;
            db.kv_put_raw(
                DbId::MerkleRows,
                &path,
                &psibase_provable::value_hash(value),
            )?;
            usage.objectiveAdded += u64::from(!held) * MERKLE_KEY_COST;
        }
        tc.storage_usage.set(usage);
        Ok(())
    }

    fn merkle_event(
        cx: &mut HostContext<'_, Self>,
        emitter: u64,
        key: Span,
        value: Span,
    ) -> HostResult<u32> {
        let tc = tc_of(cx);
        merkle_writes(&tc, 1)?;
        let (memory, host) = cx.memory_and_host();
        let caller = host.code.codeNum;
        // (the row as it is now: the service may be named in the block,
        // or the transaction, that it first emits in)
        if emitter != caller.value {
            let config = tc
                .block_context
                .db
                .kv_get_or_default::<psibase::IndexConfigRow, _>(
                    psibase::IndexConfigRow::DB,
                    &nt::index_config_key(),
                )?;
            check_as(
                config.root_service() == Some(caller),
                Cause::Refused,
                "a service emits merkle events in its own name only",
            )?;
        }
        let leaf = psibase_provable::event(emitter, memory.slice(key)?, memory.slice(value)?);
        Ok(tc.block_context.db.push_merkle_event(leaf))
    }

    fn merkle_count(cx: &mut HostContext<'_, Self>) -> HostResult<u32> {
        Ok(tc_of(cx).merkle_entries.get()[0])
    }

    /// In a query only, whose state is the head's: a transaction reads
    /// nothing of the tree, which each node may have in its own form. (A
    /// call a transaction makes in subjective mode has a query's mode.)
    fn merkle_prove(
        cx: &mut HostContext<'_, Self>,
        key: Span,
        value: u32,
        value_len: u32,
        dest: u32,
        dest_size: i32,
    ) -> HostResult<i64> {
        let tc = tc_of(cx);
        tc.fail_if_told()?;
        check_as(
            db_mode_of(&tc) == DbMode::rpc() && !tc.in_changed_mode(),
            Cause::Refused,
            "a proof is made for a query only",
        )?;
        let (memory, host) = cx.memory_and_host();
        let path = psibase_provable::path(
            psibase_provable::Kind::Row,
            host.code.codeNum.value,
            memory.slice(key)?,
        );
        let value = if value_len == u32::MAX {
            None
        } else {
            let value = memory.slice(Span {
                ptr: value,
                len: value_len,
            })?;
            Some(psibase_provable::value_hash(value))
        };
        let (events, proof) =
            crate::state_tree::prove_to_head(&tc.block_context.db, &path, value.as_ref())?;
        let answer = [&events[..], &proof.to_bytes()].concat();
        Ok(deliver(cx, &answer, answer.len(), dest, dest_size)?)
    }

    /// In every kind of run (a transaction, a trial, a query, a callback,
    /// proof verification, an index thread): nothing is read but the
    /// caller's memory, and nothing of the node changes. On an index
    /// thread that counts gas: `HOST_CALL` (taken on entry) and
    /// `SHA256_BYTE` for each byte of `data`.
    fn sha256(cx: &mut HostContext<'_, Self>, data: Span, out: Ptr<[u8; 32]>) -> HostResult<()> {
        if cx.host().index_service {
            check_as(
                cx.charge_gas(u64::from(data.len).saturating_mul(crate::index_gas::SHA256_BYTE)),
                Cause::Gas,
                "the event is out of gas",
            )?;
        } else if cx.host().claim_gas {
            // (a hashed byte in place of a copied one; nothing for the 32
            // bytes written)
            claim_charge(
                cx,
                u64::from(data.len).saturating_mul(psizam::engine::claim_draws::BYTE_HASHED),
            )?;
        }
        let mut memory = cx.memory();
        // (the two ranges may overlap: the digest is complete before it
        // is written)
        let digest: [u8; 32] = {
            use sha2_11::Digest;
            sha2_11::Sha256::digest(memory.slice(data)?).into()
        };
        memory
            .slice_mut(Span {
                ptr: out.ptr,
                len: 32,
            })?
            .copy_from_slice(&digest);
        Ok(())
    }

    fn file_append(cx: &mut HostContext<'_, Self>, name: Span, data: Span) -> HostResult<i32> {
        let tc = tc_of(cx);
        let (memory, host) = cx.memory_and_host();
        let files = files_of(host, &db_mode_of(&tc))?;
        let appended = files.append(host.code.codeNum, memory.slice(name)?, memory.slice(data)?);
        Ok(if appended.is_some() { 0 } else { -1 })
    }

    fn file_commit(cx: &mut HostContext<'_, Self>, pending: Span, name: Span) -> HostResult<i32> {
        let tc = tc_of(cx);
        let (memory, host) = cx.memory_and_host();
        let files = files_of(host, &db_mode_of(&tc))?;
        let done = files.commit(
            host.code.codeNum,
            memory.slice(pending)?,
            memory.slice(name)?,
        );
        Ok(if done { 0 } else { -1 })
    }

    fn file_remove(cx: &mut HostContext<'_, Self>, name: Span, pending: u32) -> HostResult<i32> {
        let tc = tc_of(cx);
        let (memory, host) = cx.memory_and_host();
        let files = files_of(host, &db_mode_of(&tc))?;
        let done = files.remove(host.code.codeNum, memory.slice(name)?, pending != 0);
        Ok(if done { 0 } else { -1 })
    }

    /// The size as 8 bytes, little-endian, in the result buffer.
    fn file_size(cx: &mut HostContext<'_, Self>, name: Span, pending: u32) -> HostResult<i64> {
        let tc = tc_of(cx);
        let (memory, host) = cx.memory_and_host();
        let files = files_of(host, &db_mode_of(&tc))?;
        Ok(files
            .size(host.code.codeNum, memory.slice(name)?, pending != 0)
            .map_or(-1, |size| size as i64))
    }

    fn file_read(
        cx: &mut HostContext<'_, Self>,
        name: Span,
        offset: u64,
        dest: u32,
        dest_size: i32,
    ) -> HostResult<i64> {
        // What one call returns is bounded like any other value a service
        // reads (`MAX_FILE_READ`); the destination's size is the length
        // asked for.
        const MAX_READ: usize = 8 * 1024 * 1024;
        let tc = tc_of(cx);
        let length = if dest_size == 0 {
            MAX_READ
        } else {
            (dest_size.unsigned_abs() as usize).min(MAX_READ)
        };
        let data = {
            let (memory, host) = cx.memory_and_host();
            let files = files_of(host, &db_mode_of(&tc))?;
            files.read(host.code.codeNum, memory.slice(name)?, offset, length)
        };
        let Some(data) = data else {
            return Ok(-1);
        };
        Ok(deliver(cx, &data, data.len(), dest, dest_size)?)
    }

    fn socket_subscribe(
        cx: &mut HostContext<'_, Self>,
        fd: i32,
        subscription: Span,
    ) -> HostResult<i32> {
        let tc = tc_of(cx);
        let db_mode = db_mode_of(&tc);
        check_sockets(cx.host(), &db_mode, "subscribe a socket")?;
        check_as(
            db_mode.sockets,
            Cause::Refused,
            "Sockets disabled during speculative execution",
        )?;
        let (memory, _) = cx.memory_and_host();
        let Some(subscription) = crate::ui_events::parse_subscription(memory.slice(subscription)?)
        else {
            return Err(
                Error::caused(Cause::Argument, "Malformed arguments to socketSubscribe").into(),
            );
        };
        let system = &tc.block_context.system_context;
        // A node that keeps no events, or serves no sockets
        let hub = system.ui_events.borrow().clone();
        let Some(hub) = hub.filter(|hub| {
            hub.enabled() && hub.serve_sockets.load(std::sync::atomic::Ordering::Relaxed)
        }) else {
            return Ok(-WASI_ERRNO_NOSYS);
        };
        let Some(socket) = system.sockets().and_then(|sockets| sockets.get(fd)) else {
            return Ok(-crate::socket::WASI_ERRNO_BADF);
        };
        let Some(sink) = socket.ui_event_sink() else {
            return Ok(-crate::socket::WASI_ERRNO_NOTSUP);
        };
        if !hub.subscribe(sink, subscription) {
            // Rust only: too many subscriptions wait for the hub's thread
            // (`ui_event_stream::MAX_SUBSCRIPTIONS_WAITING`). EAGAIN.
            return Ok(-6);
        }
        Ok(0)
    }

    /// The node's vault. The caller's account is put before the names it
    /// gives; x-admin alone has the admin methods. A vault that is locked
    /// or not there is said in the reply: this fails only for a caller
    /// that may not ask at all.
    fn vault(cx: &mut HostContext<'_, Self>, request: Span) -> HostResult<u32> {
        let tc = tc_of(cx);
        let (memory, host) = cx.memory_and_host();
        check_as(
            db_mode_of(&tc).is_subjective,
            Cause::Refused,
            "The vault is only available during subjective execution",
        )?;
        check_as(
            host.is_local(),
            Cause::Refused,
            "Service is not allowed to ask the node's vault",
        )?;
        let caller = host.code.codeNum.to_string();
        let admin = caller == "x-admin";
        // What an admin asks is not repeatable: a touch is used up by its
        // use, a challenge is one of a few. A run that has asked is
        // finished where it is, never given up and started again (a run
        // already stopped at its limit asks from its second start).
        if admin {
            tc.block_context
                .system_context
                .shared_database
                .commit_run()?;
        }
        let vault = tc.block_context.system_context.vault.borrow().clone();
        let mut guard = vault
            .as_ref()
            .map(|vault| vault.lock().unwrap_or_else(|e| e.into_inner()));
        let reply = psinode_vault::handle_packed(
            guard.as_deref_mut(),
            &caller,
            admin,
            memory.slice(request)?,
        );
        Ok(host.set_result(reply))
    }

    fn events_region(cx: &mut HostContext<'_, Self>, region: Span) -> HostResult<u32> {
        indexer_of(cx.host())?.register_region((region.ptr, region.len))?;
        Ok(0)
    }

    fn events_wait(cx: &mut HostContext<'_, Self>, region: Span, consumed: u32) -> HostResult<u32> {
        let port = indexer_of(cx.host())?;
        let tc = tc_of(cx);
        let (mut memory, _) = cx.memory_and_host();
        let result = port.wait_events(
            (region.ptr, region.len),
            memory.slice_mut(region)?,
            consumed,
        )?;
        if result == crate::event_indexer::FINISHED {
            tc.block_context.indexer_finished.set(true);
        }
        Ok(result as u32)
    }
}

impl NativeFunctions {
    /// The body of `kvGetStorageUsage` without its privilege check, for
    /// `psitest`: the storage use of the execution becomes the result.
    pub fn kv_get_storage_usage_result(&mut self) -> u32 {
        let packed = psio::to_pssz(&self.tc().storage_usage.get());
        self.set_result(packed)
    }
}

#[cfg(test)]
mod stored_code_count_tests {
    use super::*;

    fn row(inflated_size: u32) -> (Vec<u8>, Vec<u8>) {
        let code = b"any bytes: the count reads the row, not its code".to_vec();
        let row = CodeByHashRow {
            codeHash: psibase::sha256(&code),
            vmType: 1,
            vmVersion: 1,
            inflatedSize: inflated_size,
            code,
        };
        (psio::to_key(&row.key()), psio::to_pssz(&row))
    }

    /// What one write adds to the two counters of the objective databases
    /// (doc/consensus/storage-billing.md): a row of stored code is counted
    /// as added, and never as removed, whether it is removed or written
    /// over by a row that counts less (which only a row no block wrote,
    /// one that came with a snapshot, can be).
    #[test]
    fn a_row_of_stored_code_is_counted_when_it_is_written_and_never_when_it_goes() {
        let (key, large) = row(1000);
        let (_, small) = row(100);
        let count = |value: &[u8]| stored_row_cost(DbId::Native, &key, value);
        assert_eq!(count(&large), psibase::storage_cost(37, 4000));
        assert_eq!(count(&small), psibase::storage_cost(37, 400));
        let change = |before: Option<&[u8]>, after: Option<&[u8]>| {
            counted_change(DbId::Native, &key, before, after)
        };
        assert_eq!(change(None, Some(&large)), (count(&large), 0), "written");
        assert_eq!(change(Some(&large), Some(&large)), (0, 0), "the same again");
        assert_eq!(change(Some(&large), None), (0, 0), "removed");
        assert_eq!(
            change(Some(&large), Some(&small)),
            (0, 0),
            "written over by less"
        );
        assert_eq!(
            change(Some(&small), Some(&large)),
            (count(&large) - count(&small), 0),
            "written over by more"
        );
        assert_eq!(change(None, None), (0, 0), "nothing there, nothing written");

        // Any other row, of any database that is counted: both ways.
        let other = [0u8, 2, 0, 1, 2, 3, 4, 5, 6, 7, 8];
        for db in [DbId::Native, DbId::Service] {
            let cost = |len: usize| psibase::storage_cost(other.len() as u64, len as u64);
            let change = |before: Option<&[u8]>, after: Option<&[u8]>| {
                counted_change(db, &other, before, after)
            };
            assert_eq!(change(None, Some(&[1; 90])), (cost(90), 0));
            assert_eq!(change(Some(&[1; 90]), None), (0, cost(90)));
            assert_eq!(
                change(Some(&[1; 90]), Some(&[1; 40])),
                (0, cost(90) - cost(40))
            );
            assert_eq!(
                change(Some(&[1; 40]), Some(&[1; 90])),
                (cost(90) - cost(40), 0)
            );
            assert_eq!(change(Some(&[1; 40]), Some(&[2; 40])), (0, 0));
        }
        // The same key bytes in a service's database are no row of code.
        assert_eq!(
            counted_change(DbId::Service, &key, Some(&large), None),
            (0, psibase::storage_cost(37, large.len() as u64))
        );
    }
}

#[cfg(test)]
mod random_bytes_tests {
    use super::*;

    #[test]
    fn a_fill_is_written_to_its_end_and_differs_from_the_next() {
        let (mut first, mut second) = ([0u8; 64], [0u8; 64]);
        random_bytes(&mut first).unwrap();
        random_bytes(&mut second).unwrap();
        assert_ne!(first, second);
        assert_ne!(first[..8], [0; 8]);
        assert_ne!(first[56..], [0; 8]);
    }
}

#[cfg(test)]
mod config_row_tests {
    use super::*;

    /// The row of the index threads' settings: 16 bytes in one fixed
    /// form (two u32 and an account, little-endian), under table 24 of
    /// `native`. The node checks it whoever writes it.
    #[test]
    fn the_index_settings_are_a_row_of_their_own() {
        use psibase::IndexConfigRow;
        let row = IndexConfigRow::default();
        let key = psio::to_key(&row.key());
        assert_eq!(key, [0, 24, 0]);
        let bytes = psio::to_pssz(&row);
        assert_eq!(bytes, [7, 0, 0, 0, 0xe8, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(row.root_service(), None);
        let verify =
            |key: &[u8], bytes: &[u8]| verify_index_config_row(key, bytes).map_err(|e| e.what());
        assert_eq!(verify(&key, &bytes), Ok(()));
        let named = IndexConfigRow {
            eventRootService: AccountNumber::new(5),
            ..row.clone()
        };
        assert_eq!(named.root_service(), Some(AccountNumber::new(5)));
        assert_eq!(verify(&key, &psio::to_pssz(&named)), Ok(()));
        // Any other length is not the row
        assert_eq!(
            verify(&key, &bytes[..12]).unwrap_err(),
            "IndexConfigRow has invalid format"
        );
        let mut longer = bytes.clone();
        longer.push(0);
        assert_eq!(
            verify(&key, &longer).unwrap_err(),
            "IndexConfigRow has invalid format"
        );
        assert_eq!(
            verify(&[0, 24, 0, 0], &bytes).unwrap_err(),
            "IndexConfigRow has incorrect key"
        );
        // A block holds at most 65,535 index requests
        let most = IndexConfigRow {
            maxCannotFailEventsPerBlock: 65_535,
            ..row.clone()
        };
        assert_eq!(verify(&key, &psio::to_pssz(&most)), Ok(()));
        let over = IndexConfigRow {
            maxCannotFailEventsPerBlock: 65_536,
            ..row.clone()
        };
        assert_eq!(
            verify(&key, &psio::to_pssz(&over)).unwrap_err(),
            "maxCannotFailEventsPerBlock is more than the index requests a block may hold"
        );
    }

    fn verify_bytes(row: &ConfigRow, bytes: &[u8]) -> std::result::Result<(), String> {
        verify_config_row(&psio::to_key(&row.key()), bytes).map_err(|e| e.what())
    }
    fn verify(row: &ConfigRow) -> std::result::Result<(), String> {
        verify_bytes(row, &psio::to_pssz(row))
    }

    /// The range of the two call limits (gofractally/psibase#2409), checked
    /// when the row is written whoever writes it: nothing the node accepts
    /// leaves the chain unable to set them again.
    #[test]
    fn the_call_limits_have_a_range() {
        let with = |depth: Option<u32>, services: Option<u32>| ConfigRow {
            maxCallDepth: depth,
            maxServicesPerTransaction: services,
            ..ConfigRow::default()
        };
        let (d0, d1) = (ConfigRow::CALL_DEPTH_FLOOR, ConfigRow::CALL_DEPTH_CEILING);
        let (s0, s1) = (
            ConfigRow::SERVICES_PER_TRANSACTION_FLOOR,
            ConfigRow::SERVICES_PER_TRANSACTION_CEILING,
        );
        assert_eq!(verify(&ConfigRow::default()), Ok(()));
        assert_eq!(verify(&with(Some(d0), Some(s0))), Ok(()));
        assert_eq!(verify(&with(Some(d1), Some(s1))), Ok(()));
        for depth in [0, 1, d0 - 1] {
            assert_eq!(
                verify(&with(Some(depth), None)),
                Err("maxCallDepth too small for the transaction that sets it".to_string())
            );
        }
        assert_eq!(
            verify(&with(Some(d1 + 1), None)),
            Err("maxCallDepth too big for a trace to be encoded".to_string())
        );
        for services in [0, 1, s0 - 1] {
            assert_eq!(
                verify(&with(None, Some(services))),
                Err(
                    "maxServicesPerTransaction too small for the transaction that sets it"
                        .to_string()
                )
            );
        }
        assert_eq!(
            verify(&with(None, Some(s1 + 1))),
            Err("maxServicesPerTransaction too big".to_string())
        );
    }

    /// Storage billing (gofractally/psibase#2509): what a row is counted
    /// as, and the bytes of a result, as the shared vectors have them. The
    /// function is the one `kvPut` and `kvRemove` call.
    #[test]
    fn the_storage_cost_is_as_the_vectors_say() {
        let vectors: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../doc/consensus/vectors/storage-billing.json"
        ))
        .unwrap();
        // Every number is an exact u64 (some are over 2^53): `as_u64` is
        // None for one that was read as floating point.
        let cases = vectors["cost"].as_array().unwrap();
        assert!(cases.len() >= 320);
        for case in cases {
            let n = case["n"].as_u64().unwrap();
            let cost = case["cost"].as_u64().unwrap();
            assert_eq!(psibase::storage_cost(0, n), cost, "{case}");
            assert_eq!(psibase::storage_cost(n, 0), cost, "{case}");
            assert_eq!(psibase::storage_cost(n / 2, n - n / 2), cost, "{case}");
        }
        let cases = vectors["costOfLengths"].as_array().unwrap();
        assert!(cases.len() >= 20);
        for case in cases {
            assert_eq!(
                psibase::storage_cost(
                    case["keyLen"].as_u64().unwrap(),
                    case["valueLen"].as_u64().unwrap()
                ),
                case["cost"].as_u64().unwrap(),
                "{case}"
            );
        }
        assert!(vectors["usage"].as_array().unwrap().len() >= 4);
        for case in vectors["usage"].as_array().unwrap() {
            let n = |name: &str| case[name].as_u64().unwrap();
            let usage = psibase::StorageUsage {
                objectiveAdded: n("objectiveAdded"),
                objectiveRemoved: n("objectiveRemoved"),
                writeOnlyAdded: n("writeOnlyAdded"),
                writeOnlyRemoved: n("writeOnlyRemoved"),
            };
            let hex: String = psio::to_pssz(&usage)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            assert_eq!(hex, case["bytes"].as_str().unwrap());
        }
    }

    /// A row has one encoding: the default row written with its two absent
    /// members spelled out is refused.
    #[test]
    fn a_config_row_that_is_not_canonical_is_refused() {
        let row = ConfigRow::default();
        let canonical = psio::to_pssz(&row);
        assert_eq!(canonical[0], 0x14);
        let mut spelled = canonical.clone();
        spelled[0] = 0x16;
        spelled.extend_from_slice(&[0x16, 0x16]);
        assert_eq!(
            verify_bytes(&row, &spelled),
            Err("ConfigRow has invalid format".to_string())
        );
        // and bytes after the row
        let mut longer = canonical.clone();
        longer.push(0);
        assert_eq!(
            verify_bytes(&row, &longer),
            Err("ConfigRow has invalid format".to_string())
        );
        assert_eq!(verify_bytes(&row, &canonical), Ok(()));
    }

    /// The row as it was before gofractally/psibase#2509, with the two
    /// storage numbers after `maxServicesPerTransaction`. Only its bytes
    /// are of interest here.
    #[derive(psio::PsszPack)]
    #[allow(non_snake_case)]
    struct ConfigRowBefore2509 {
        maxKeySize: u32,
        maxValueSize: u32,
        maxBlockSize: u32,
        maxUiEvents: u32,
        maxHistoryEvents: u32,
        maxCallDepth: Option<u32>,
        maxServicesPerTransaction: Option<u32>,
        storageRowOverhead: Option<u32>,
        storageMinObject: Option<u32>,
    }

    /// A config row of a chain made before gofractally/psibase#2509
    /// (doc/consensus/storage-billing.md, "What a row costs"). The row in
    /// the form it has now is accepted. A row with one of the two removed
    /// members set is refused where it is written, whoever writes it. Where
    /// such a row is already stored the node reads it: its other members
    /// count and the two are not looked at.
    #[test]
    fn a_config_row_with_a_removed_storage_member_is_refused_when_written_and_read_without_it_when_stored(
    ) {
        let unhex = |text: &str| -> Vec<u8> {
            (0..text.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
                .collect()
        };
        let default = ConfigRow::default();
        // What a stored read is: `Database::kv_get` decodes with this.
        let stored = |bytes: &[u8]| psio::from_pssz::<ConfigRow>(bytes).map_err(|e| e.to_string());

        // The form of today: the default row, and a row with both members
        // it still has at its end.
        let now = unhex("148000000000008000000040000020000000e00000");
        assert_eq!(now, psio::to_pssz(&default));
        assert_eq!(verify_bytes(&default, &now), Ok(()));
        assert_eq!(stored(&now), Ok(default.clone()));
        let limits = ConfigRow {
            maxCallDepth: Some(ConfigRow::CALL_DEPTH_FLOOR),
            maxServicesPerTransaction: Some(ConfigRow::SERVICES_PER_TRANSACTION_FLOOR),
            ..default.clone()
        };
        let limits_bytes = psio::to_pssz(&limits);
        assert_eq!(limits_bytes[0], 0x16);
        assert_eq!(verify_bytes(&limits, &limits_bytes), Ok(()));
        assert_eq!(stored(&limits_bytes), Ok(limits.clone()));

        // The form before: the same five numbers, then four optional
        // members, of which the last two were `storageRowOverhead` and
        // `storageMinObject`.
        let before = |depth: Option<u32>, overhead: Option<u32>, min_object: Option<u32>| {
            psio::to_pssz(&ConfigRowBefore2509 {
                maxKeySize: default.maxKeySize,
                maxValueSize: default.maxValueSize,
                maxBlockSize: default.maxBlockSize,
                maxUiEvents: default.maxUiEvents,
                maxHistoryEvents: default.maxHistoryEvents,
                maxCallDepth: depth,
                maxServicesPerTransaction: None,
                storageRowOverhead: overhead,
                storageMinObject: min_object,
            })
        };
        // Neither set: the same bytes as today's row, and the same row.
        assert_eq!(before(None, None, None), now);
        for (overhead, min_object, bytes) in [
            (
                Some(128),
                None,
                "178000000000008000000040000020000000e0000017171780000000",
            ),
            (
                None,
                Some(128),
                "188000000000008000000040000020000000e000001818181880000000",
            ),
            (
                Some(64),
                Some(32),
                "188000000000008000000040000020000000e000001818181c4000000020000000",
            ),
        ] {
            let bytes = unhex(bytes);
            assert_eq!(bytes, before(None, overhead, min_object));
            assert_eq!(
                verify_bytes(&default, &bytes),
                Err("ConfigRow has invalid format".to_string()),
                "{overhead:?} {min_object:?}"
            );
            assert_eq!(
                stored(&bytes),
                Ok(default.clone()),
                "{overhead:?} {min_object:?}"
            );
        }
        // The members before the two are read from a stored row that has
        // them all.
        let all = before(Some(ConfigRow::CALL_DEPTH_FLOOR), Some(64), Some(32));
        assert_eq!(all[0], 0x18);
        assert_eq!(
            verify_bytes(&default, &all),
            Err("ConfigRow has invalid format".to_string())
        );
        assert_eq!(
            stored(&all),
            Ok(ConfigRow {
                maxCallDepth: Some(ConfigRow::CALL_DEPTH_FLOOR),
                ..default.clone()
            })
        );
    }
}
