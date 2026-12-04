//! One service in one transaction (`ExecutionContext.hpp`, and
//! `ExecutionContextImpl` of `ExecutionContextWasmtime.cpp:515-906`): which
//! code runs for an account, the instance, its initialization, the stack
//! budget around a call, and the entry points.
//!
//! The engine is `psizam::engine`; this is the chain policy on top of it.

use crate::action_context::ActionContext;
use crate::error::{check, Error, Result};
use crate::native_functions::{vm_options, NativeFunctions};
use crate::transaction_context::TransactionContext;
use psibase as nt;
use psibase::{AccountNumber, CodeByHashRow, CodeRow, DbId, VMOptions};
use psizam::engine::{
    CodeKey, Compiled, EntryPoint, HostContext, Instance, InstanceLimits, ObtainError, Scope,
    NATIVE_BYTES_PER_BUDGET, SERVICE_NATIVE_STACK_BYTES,
};
use crate::db::Database;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

/// C++ `ExecutionContext::callerSudo`: the caller acts as another sender.
pub const CALLER_SUDO: u64 = 1 << 62;
/// C++ `ExecutionContext::isLocal`: the service is the node's, not the
/// chain's.
pub const IS_LOCAL: u64 = 1 << 63;

pub struct ExecutionContext {
    pub transaction_context: Weak<TransactionContext>,
    /// The code row, flags masked (`getCode`, verify mode).
    pub code: CodeRow,
    vm_options: psizam::admission::VmOptions,
    key: CodeKey,
    compiled: Compiled,
    /// Made by the first call (`init`). Borrowed for as long as wasm of the
    /// service is on the stack.
    instance: RefCell<Option<Instance<NativeFunctions>>>,
    /// The host function of this service that is suspended in a call into
    /// services, if any: the way back into the instance while the engine
    /// has it borrowed. Set and reset by `native_functions::nested`.
    pub(crate) active: Cell<*mut HostContext<'static, NativeFunctions>>,
    /// The instance is running its start function or `start` export.
    initializing: Cell<bool>,
    this: Weak<ExecutionContext>,
}

/// What this thread found when it opened services, for one epoch of each
/// database (see [`open_service_code`]). One thread's own: nothing here is
/// shared, locked or counted. C++ `Remembered` in `ServiceCode.cpp`.
#[derive(Default)]
struct Remembered {
    /// The masked row of a chain service whose record exists.
    chain_epoch: u64,
    chain: HashMap<AccountNumber, CodeRow>,
    /// The masked row of a node-local service whose record exists, or
    /// `None`: the account has no node-local code.
    local_epoch: u64,
    local: HashMap<AccountNumber, Option<CodeRow>>,
}
/// No more accounts than this are remembered per database: any name can be
/// asked for.
const MAX_REMEMBERED: usize = 4096;

thread_local! {
    static REMEMBERED: RefCell<Remembered> = RefCell::default();
}

/// Which of the two memories of [`Remembered`] a call is about.
trait Memory<V> {
    fn of(remembered: &mut Remembered) -> (&mut u64, &mut HashMap<AccountNumber, V>);
}
struct Chain;
struct Local;
impl Memory<CodeRow> for Chain {
    fn of(r: &mut Remembered) -> (&mut u64, &mut HashMap<AccountNumber, CodeRow>) {
        (&mut r.chain_epoch, &mut r.chain)
    }
}
impl Memory<Option<CodeRow>> for Local {
    fn of(r: &mut Remembered) -> (&mut u64, &mut HashMap<AccountNumber, Option<CodeRow>>) {
        (&mut r.local_epoch, &mut r.local)
    }
}

// `find` and `keep` borrow the thread's memory for their own length and for
// nothing else: no read of the database is made while it is borrowed, so
// whatever a read comes to call, it cannot find the memory in use.

fn find<M: Memory<V>, V: Clone>(epoch: u64, service: AccountNumber) -> Option<V> {
    if epoch == 0 {
        return None;
    }
    REMEMBERED.with(|remembered| {
        let mut remembered = remembered.borrow_mut();
        let (held, map) = M::of(&mut remembered);
        if epoch != *held {
            return None;
        }
        map.get(&service).cloned()
    })
}

/// `epoch` is what the database read at before the rows were read. It is
/// kept only if the database still reads at that epoch: then no write of
/// the code tables came between the reads.
fn keep<M: Memory<V>, V>(
    database: &Database,
    db: DbId,
    epoch: u64,
    service: AccountNumber,
    value: V,
) {
    if epoch == 0 || database.code_epoch(db) != epoch {
        return;
    }
    REMEMBERED.with(|remembered| {
        let mut remembered = remembered.borrow_mut();
        let (held, map) = M::of(&mut remembered);
        if *held != epoch || map.len() >= MAX_REMEMBERED {
            map.clear();
            *held = epoch;
        }
        map.insert(service, value);
    })
}

#[cfg(test)]
thread_local! {
    /// Tests only: called after the epoch was read and before the rows are,
    /// with the database about to be read, so that a test can make a write
    /// of the code tables fall between the two.
    static BETWEEN_EPOCH_AND_ROWS: RefCell<Option<Box<dyn Fn(DbId)>>> = const { RefCell::new(None) };
}
#[cfg(test)]
fn between_epoch_and_rows(db: DbId) {
    BETWEEN_EPOCH_AND_ROWS.with(|hook| {
        if let Some(hook) = &*hook.borrow() {
            hook(db)
        }
    })
}
#[cfg(not(test))]
#[inline(always)]
fn between_epoch_and_rows(_: DbId) {}

fn has_record(database: &Database, db: DbId, code: &CodeRow) -> Result<bool> {
    let key = nt::code_by_hash_key(&code.codeHash, code.vmType, code.vmVersion);
    Ok(database.kv_contains(db, &psio::to_key(&key))?)
}

/// Which code runs for `service`, and the database its record is in: the
/// reads made when a service is opened (an execution context is created for
/// it), gofractally/psibase#2402. C++ `openServiceCode` (`ServiceCode.hpp`),
/// which was `ExecutionContextImpl::getCode` and the check after it.
///
/// The reads, in this order, with what each decides:
///
/// 1. `subjective` only (the modes that run node-local services: callbacks
///    and queries, and the calls of a transaction made in such a mode): the
///    `CodeRow` at `code_key(service)` in `nativeSubjective`. A row with a
///    code hash makes the service a node-local one: its flags are the row's
///    `LOCAL_SERVICE_FLAGS` plus [`IS_LOCAL`], and its record is looked for
///    in `nativeSubjective`. No row, or a row without a hash: go on.
/// 2. Otherwise the `CodeRow` at `code_key(service)` in `native`. No row:
///    "unknown service account: <service>". No hash: "service account has
///    no code". Its flags are the row's `CHAIN_SERVICE_FLAGS`.
/// 3. Whether the `CodeByHashRow` at `code_by_hash_key(codeHash, vmType,
///    vmVersion)` exists in the database the row came from. If not:
///    "service code record is missing". (The code itself is read only by a
///    node that has to compile it; the record must exist all the same, so
///    that a node with the module and one without agree.)
///
/// A service is opened once per transaction context and mode; the reads
/// repeated because every transaction, callback and request is a context of
/// its own: 113 of the 410 store lookups of a pushed transfer, 51 of 169 of
/// an idle block, 18 of 54 of a page request, for rows that change only
/// when code is set.
///
/// # What is remembered of an open
///
/// What the reads found is remembered, on the thread that read, under the
/// epoch the database read at ([`Database::code_epoch`]), and used again by
/// an open on that thread whose database reads at the same epoch. An epoch
/// names one content of the code tables of one database: any write of a key
/// of those tables, through any context, ends it for whoever can see the
/// write, and a state that such a write did not touch keeps it. So:
///
/// - a write of a code row or record by this transaction, earlier in the
///   same action or in an earlier one: the session has no epoch from that
///   write on, and every later open reads the store. (A service that is
///   already open keeps the code it was opened with until its transaction
///   context ends, as before: that is the map of execution contexts, which
///   this does not touch.)
/// - a transaction that is rolled back after such a write: nothing was
///   remembered while the write was visible, because the session had no
///   epoch; the session has none until its block ends.
/// - a block that sets code: its state has an epoch of its own; the states
///   before it, and the forks beside it, keep theirs.
/// - a fork switch: a context reads at the epoch of the state it is on.
///   States on two forks share an epoch only if no block between them and
///   their common ancestor wrote the code tables.
/// - a speculative run or a query on the head while a block is made on
///   another thread: each thread remembers for itself, and the block's own
///   writes are visible to nobody else until its state is the head.
/// - a node-local service installed, changed or removed: the publication
///   ends the node-local epoch for every thread; inside the section that
///   makes the change there is none from the write on.
///
/// Only a successful open is remembered (and, for step 1, that the service
/// is no node-local one): every refusal is found by reading. The errors and
/// their texts are as before. A read is timed but not metered or billed, so
/// no objective value changes; what a read also was is one more point at
/// which a run whose time is up stops, and a remembered open has two or
/// three fewer of those.
///
/// Locks: none. The epoch of `native` is a field of the revision; that of
/// `nativeSubjective` is in this thread's copy of the published value,
/// which is looked at with one load of a line nobody writes between
/// publications (`published.rs`). The thread's memory is borrowed by `find`
/// and `keep` only, never across a read.
///
/// The whole argument rests on [`Database::code_epoch`] (`db.rs`).
fn open_service_code(
    database: &Database,
    service: AccountNumber,
    subjective: bool,
) -> Result<(CodeRow, DbId)> {
    if subjective {
        // Check subjective first, then objective
        let epoch = database.code_epoch(DbId::NativeSubjective);
        match find::<Local, _>(epoch, service) {
            Some(Some(known)) => return Ok((known, DbId::NativeSubjective)),
            Some(None) => {}
            None => {
                between_epoch_and_rows(DbId::NativeSubjective);
                let ca = database
                    .kv_get::<CodeRow, _>(DbId::NativeSubjective, &nt::code_key(service))?;
                let mut local = None;
                if let Some(mut ca) = ca {
                    if ca.codeHash != [0u8; 32] {
                        ca.flags &= CodeRow::LOCAL_SERVICE_FLAGS;
                        ca.flags |= IS_LOCAL;
                        check(
                            has_record(database, DbId::NativeSubjective, &ca)?,
                            "service code record is missing",
                        )?;
                        local = Some(ca);
                    }
                }
                keep::<Local, _>(
                    database,
                    DbId::NativeSubjective,
                    epoch,
                    service,
                    local.clone(),
                );
                if let Some(ca) = local {
                    return Ok((ca, DbId::NativeSubjective));
                }
            }
        }
    }
    // Use objective service
    let epoch = database.code_epoch(DbId::Native);
    if let Some(known) = find::<Chain, _>(epoch, service) {
        return Ok((known, DbId::Native));
    }
    between_epoch_and_rows(DbId::Native);
    let ca = database.kv_get::<CodeRow, _>(DbId::Native, &nt::code_key(service))?;
    let Some(mut ca) = ca else {
        return Err(Error::msg(format!("unknown service account: {service}")));
    };
    check(ca.codeHash != [0u8; 32], "service account has no code")?;
    ca.flags &= CodeRow::CHAIN_SERVICE_FLAGS;
    check(
        has_record(database, DbId::Native, &ca)?,
        "service code record is missing",
    )?;
    keep::<Chain, _>(database, DbId::Native, epoch, service, ca.clone());
    Ok((ca, DbId::Native))
}

impl ExecutionContext {
    /// C++ `ExecutionContextImpl`'s constructor: finds the code and its
    /// compiled module. Nothing runs.
    pub fn new(
        tc: &Rc<TransactionContext>,
        options: &VMOptions,
        service: AccountNumber,
    ) -> Result<Rc<ExecutionContext>> {
        let database = &tc.block_context.db;
        // Which code runs, and that its record exists. The reads are
        // remembered for as long as the code tables they were made from
        // are unchanged (`open_service_code`).
        let (mut code, db) =
            open_service_code(database, service, tc.db_mode.get().is_subjective)?;
        // The code itself is read only to compile it. The record must
        // still exist, so that a node with the module cached and one
        // without agree (`open_service_code` has checked that it does).
        let code_key = nt::code_by_hash_key(&code.codeHash, code.vmType, code.vmVersion);
        check(code.vmType == 0, "vmType is not 0")?;
        // The version a service was deployed under selects the execution
        // policy its code keeps until it is next deployed.
        check(
            psizam::admission::FloatProfile::of_vm_version(code.vmVersion).is_some(),
            "vmVersion is not supported",
        )?;
        if tc.db_mode.get().verify_only {
            check(
                code.flags & CodeRow::IS_VERIFY != 0,
                &format!("service account {service} cannot be used in verify mode"),
            )?;
            // Ignore all other flags
            code.flags &= CodeRow::IS_VERIFY;
        }
        check(
            u64::from(options.max_stack_bytes) * NATIVE_BYTES_PER_BUDGET
                <= SERVICE_NATIVE_STACK_BYTES,
            "max_stack_bytes is larger than the wasmtime engine's native stack allows",
        )?;

        let vm_options = vm_options(options);
        let key = CodeKey::new(code.codeHash, &vm_options, code.vmVersion);
        let cache = &tc.block_context.system_context.wasm_cache;
        let compiled = match cache.get(&key) {
            Some(compiled) => compiled,
            None => {
                if cache.defers() {
                    // This thread does not stop to load a module (plan
                    // T32): the run goes to a thread that does.
                    return Err(Error::msg(crate::vm_engine::MODULE_ELSEWHERE));
                }
                // Loading or compiling the code is not billed to the
                // transaction (no watchdog here). The limits may have
                // changed since the code was stored: it is admitted again
                // before it is compiled.
                // (C++ `BillingPause`)
                let compiled = tc
                    .unbilled(|| cache.obtain(&key, &vm_options, Scope::Local, || -> Result<Vec<u8>> {
                        let row = database.kv_get::<CodeByHashRow, _>(db, &code_key)?;
                        let Some(row) = row else {
                            return Err(Error::msg("service code record is missing"));
                        };
                        // TransactionContext::codeNotCompiled: whether this
                        // run compiles here, waits or does not go on is the
                        // node's rule; this node compiles here.
                        tc.code_not_compiled(&code.codeHash, code.vmVersion)?;
                        Ok(row.code)
                    }))
                    .map_err(|e| match e {
                        ObtainError::Code(error) => error,
                        other => Error::msg(other.to_string()),
                    })?;
                cache.add(&key, &compiled);
                compiled
            }
        };
        Ok(Rc::new_cyclic(|this| ExecutionContext {
            transaction_context: Rc::downgrade(tc),
            code,
            vm_options,
            key,
            compiled,
            instance: RefCell::new(None),
            active: Cell::new(std::ptr::null_mut()),
            initializing: Cell::new(false),
            this: this.clone(),
        }))
    }

    fn host(&self) -> NativeFunctions {
        NativeFunctions {
            transaction_context: self.transaction_context.clone(),
            execution_context: self.this.clone(),
            code: self.code.clone(),
            act_stack: Vec::new(),
            result_key: Vec::new(),
            result_value: Vec::new(),
            buckets: Default::default(),
        }
    }

    /// C++ `ExecutionContextImpl::run`: `enter` runs with the action as
    /// the current one and the transaction's remaining stack as the budget;
    /// what the service had before (a call of it suspended in a host
    /// function) is restored afterwards, however this ends.
    fn run(
        &self,
        tc: &TransactionContext,
        ac: ActionContext,
        entry: EntryPoint,
        name: Option<&str>,
    ) -> (ActionContext, Result<()>) {
        let started = tc.tracing.then(std::time::Instant::now);
        let stack = tc.remaining_stack.get();
        let (a, b) = (ac.action.service.value, ac.action.sender.value);
        let enter_instance = |instance: &mut Instance<NativeFunctions>| match name {
            Some(name) => instance.call_void(name),
            None => instance.enter(entry, a, b),
        };

        let active = self.active.get();
        let (mut ac, outcome) = if !active.is_null() {
            // The service is re-entered while one of its calls is suspended
            // in a host function.
            if self.initializing.get() {
                // The C++ would construct a second instance over the running
                // one here. No service does this; refuse it.
                return (
                    ac,
                    Err(Error::msg(
                        "service was called while it was being initialized",
                    )),
                );
            }
            // SAFETY: `active` was set by `native_functions::nested` to the
            // context of a host function of this instance that is waiting,
            // further down this thread's stack, for the call that led here
            // to return. It does not touch its context until then, and
            // nothing else refers to it.
            let cx = unsafe { &mut *active };
            cx.host_mut().act_stack.push(ac);
            // While the nested wasm runs, no host function is suspended at
            // this level; one that calls out again sets its own context.
            self.active.set(std::ptr::null_mut());
            let outcome = cx.run(stack, |cx| match name {
                Some(name) => cx.call_void(name),
                None => cx.enter(entry, a, b),
            });
            self.active.set(active);
            let ac = cx.host_mut().act_stack.pop().expect("pushed above");
            (ac, outcome.map_err(Error::from))
        } else {
            let mut guard = self.instance.borrow_mut();
            match guard.as_mut() {
                Some(instance) => {
                    instance.host_mut().act_stack.push(ac);
                    let outcome = instance.run(stack, enter_instance);
                    let ac = instance.host_mut().act_stack.pop().expect("pushed above");
                    (ac, outcome.map_err(Error::from))
                }
                None => {
                    // init: instantiate, the module's start function, the
                    // `start` export, then the entry point.
                    let cache = &tc.block_context.system_context.wasm_cache;
                    // Nothing runs while the instance is made (the start
                    // function is held back), so the host object gets the
                    // action once the instance exists.
                    let created = cache.instantiate(
                        &self.key,
                        &self.compiled,
                        || self.host(),
                        InstanceLimits::of(&self.vm_options),
                    );
                    match created {
                        Err(e) => (ac, Err(Error::from(e))),
                        Ok(mut instance) => {
                            tc.watch_instance(&mut instance);
                            instance.host_mut().act_stack.push(ac);
                            self.initializing.set(true);
                            let mut outcome = instance.init(stack, a);
                            self.initializing.set(false);
                            let initialized = outcome.is_ok();
                            if initialized {
                                outcome = enter_instance(&mut instance);
                            }
                            let ac = instance.host_mut().act_stack.pop().expect("pushed above");
                            if initialized {
                                *guard = Some(instance);
                            }
                            (ac, outcome.map_err(Error::from))
                        }
                    }
                }
            }
        };
        if let Some(started) = started {
            ac.action_trace.total_time =
                psio::time::Duration::from_ticks(started.elapsed().as_nanos() as i64);
        }
        // C++ `catch (...) { if (timedOut) throw TimeoutException{}; throw; }`:
        // whatever a run that was cancelled failed with, it timed out.
        let outcome = match outcome {
            Err(_) if tc.timed_out() => Err(Error::Timeout),
            other => other,
        };
        (ac, outcome)
    }

    /// C++ `onTransferControl`: what a caller exported is what the callee
    /// can import, and the other way round on return.
    fn on_transfer_control(&self, tc: &TransactionContext) {
        let mut imported = tc.imported_handles.borrow_mut();
        let mut exported = tc.exported_handles.borrow_mut();
        imported.clear();
        std::mem::swap(&mut *imported, &mut *exported);
    }

    pub fn exec_process_transaction(
        &self,
        tc: &TransactionContext,
        ac: ActionContext,
    ) -> (ActionContext, Result<()>) {
        self.run(tc, ac, EntryPoint::ProcessTransaction, None)
    }

    pub fn exec_called(
        &self,
        tc: &TransactionContext,
        caller_flags: u64,
        ac: ActionContext,
    ) -> (ActionContext, Result<()>) {
        self.on_transfer_control(tc);
        let result = if (caller_flags & (CALLER_SUDO | IS_LOCAL)) == CALLER_SUDO
            && (self.code.flags & (IS_LOCAL | CodeRow::IS_REPLACEMENT)) == IS_LOCAL
        {
            (
                ac,
                Err(Error::msg(
                    "on-chain service cannot sudo when calling a node-local service",
                )),
            )
        } else {
            self.run(tc, ac, EntryPoint::Called, None)
        };
        self.on_transfer_control(tc);
        result
    }

    pub fn exec_serve(&self, tc: &TransactionContext, ac: ActionContext) -> (ActionContext, Result<()>) {
        self.run(tc, ac, EntryPoint::Serve, None)
    }

    /// A callback named by the caller: like an entry point it takes nothing
    /// and returns nothing.
    pub fn exec(
        &self,
        tc: &TransactionContext,
        ac: ActionContext,
        name: &str,
    ) -> (ActionContext, Result<()>) {
        self.run(tc, ac, EntryPoint::Called, Some(name))
    }
}

/// A write of the code tables that falls between an open's look at the code
/// epoch and its reads: what the open then read must not be remembered
/// under the epoch it looked at. (`BETWEEN_EPOCH_AND_ROWS` is how the write
/// is put there; it exists in this test build only.) The C++ twin is
/// `ServiceCodeHookTests.cpp`.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{ConstRevisionPtr, SharedDatabase};
    use psinode_storage::{DatabaseConfig, OpenMode};

    struct Scratch(std::path::PathBuf);
    impl Scratch {
        fn new(name: &str) -> Scratch {
            let path = std::env::temp_dir().join(format!(
                "psinode-native-unit-{}-{name}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Scratch(path)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn open(scratch: &Scratch) -> SharedDatabase {
        SharedDatabase::open(
            &scratch.0.join("node"),
            &DatabaseConfig::with_sizes(1 << 27),
            OpenMode::CreateNew,
        )
        .unwrap()
    }
    fn account() -> AccountNumber {
        "vm-a".parse().unwrap()
    }
    /// Two code rows that can be told apart, and their records (the open
    /// only asks whether a record exists)
    fn put(db: &Database, place: DbId, which: u8) {
        let mut row = CodeRow {
            codeNum: account(),
            flags: 0,
            codeHash: [0; 32],
            vmType: 0,
            vmVersion: 0,
        };
        row.codeHash[0] = which;
        db.kv_put(place, &row.key(), &row).unwrap();
        let record = CodeByHashRow {
            codeHash: row.codeHash,
            vmType: 0,
            vmVersion: 0,
            code: Vec::new(),
        };
        db.kv_put(place, &record.key(), &record).unwrap();
    }
    fn opened(db: &Database, subjective: bool) -> u8 {
        open_service_code(db, account(), subjective).unwrap().0.codeHash[0]
    }
    fn with_hook<R>(hook: impl Fn(DbId) + 'static, f: impl FnOnce() -> R) -> R {
        BETWEEN_EPOCH_AND_ROWS.with(|h| *h.borrow_mut() = Some(Box::new(hook)));
        let result = f();
        BETWEEN_EPOCH_AND_ROWS.with(|h| *h.borrow_mut() = None);
        result
    }

    #[test]
    fn a_publication_between_the_look_at_the_epoch_and_the_reads_leaves_nothing_remembered() {
        let scratch = Scratch::new("hook-local");
        let shared = open(&scratch);
        let writer = shared.create_writer();
        let local = DbId::NativeSubjective;
        let db = Rc::new(Database::new(shared.clone(), shared.empty_revision()));
        let _session = db.start_write(writer.clone()).unwrap();
        let publish = {
            let db = db.clone();
            move |which: u8| {
                db.checkout_subjective().unwrap();
                put(&db, DbId::NativeSubjective, which);
                assert!(db.commit_subjective().unwrap());
            }
        };
        publish(1);
        // A context that holds what is published now: a section of a
        // database that cannot publish (no write session, so no lock) is a
        // snapshot.
        let held = Database::new(shared.clone(), shared.empty_revision());
        let _read = held.start_read().unwrap();
        held.checkout_subjective().unwrap();
        let before = held.code_epoch(local);
        assert_ne!(before, 0);
        assert_eq!(db.code_epoch(local), before);

        let calls = Rc::new(Cell::new(0));
        let result = with_hook(
            {
                let (calls, publish) = (calls.clone(), publish.clone());
                move |which| {
                    if which == DbId::NativeSubjective {
                        calls.set(calls.get() + 1);
                        if calls.get() == 1 {
                            publish(2);
                        }
                    }
                }
            },
            // The open looked at the epoch of row 1 and read row 2
            || opened(&db, true),
        );
        assert_eq!(result, 2);
        assert_eq!(calls.get(), 1);
        assert_ne!(db.code_epoch(local), before);
        // The snapshot reads at the epoch the open looked at, and its row
        // is 1. Had the open remembered what it read under that epoch, this
        // would be 2.
        assert_eq!(held.code_epoch(local), before);
        assert_eq!(opened(&held, true), 1);
        assert_eq!(opened(&db, true), 2);
        assert_eq!(opened(&held, true), 1);
        held.abort_subjective().unwrap();
        assert_eq!(opened(&held, true), 2);
    }

    #[test]
    fn a_write_of_the_chains_code_between_the_look_at_the_epoch_and_the_reads_leaves_nothing_remembered(
    ) {
        let scratch = Scratch::new("hook-chain");
        let shared = open(&scratch);
        let writer = shared.create_writer();
        let chain = DbId::Native;
        let base: ConstRevisionPtr = {
            let db = Database::new(shared.clone(), shared.empty_revision());
            let session = db.start_write(writer.clone()).unwrap();
            put(&db, chain, 1);
            session.write_revision(&[0; 32]).unwrap()
        };
        let db = Rc::new(Database::new(shared.clone(), base.clone()));
        let _session = db.start_write(writer.clone()).unwrap();
        let before = db.code_epoch(chain);
        assert_ne!(before, 0);
        let calls = Rc::new(Cell::new(0));
        let result = with_hook(
            {
                let (calls, db) = (calls.clone(), db.clone());
                move |which| {
                    if which == DbId::Native {
                        calls.set(calls.get() + 1);
                        if calls.get() == 1 {
                            put(&db, DbId::Native, 2);
                        }
                    }
                }
            },
            || opened(&db, false),
        );
        assert_eq!(result, 2);
        assert_eq!(calls.get(), 1);
        assert_eq!(db.code_epoch(chain), 0);
        // Another context on the same state reads at the epoch the open
        // looked at, and its row is 1.
        let other = Database::new(shared.clone(), base.clone());
        let _read = other.start_read().unwrap();
        assert_eq!(other.code_epoch(chain), before);
        assert_eq!(opened(&other, false), 1);
        assert_eq!(opened(&db, false), 2);
        assert_eq!(opened(&other, true), 1);
    }
}
