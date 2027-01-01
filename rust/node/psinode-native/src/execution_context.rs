//! One service in one transaction (`ExecutionContext.hpp`, and
//! `ExecutionContextImpl` of `ExecutionContextWasmtime.cpp:515-906`): which
//! code runs for an account, the instance, its initialization, the stack
//! budget around a call, and the entry points.
//!
//! The engine is `psizam::engine`; this is the chain policy on top of it.

use crate::action_context::ActionContext;
use crate::bucket_set::BucketSet;
use crate::db::Database;
use crate::db_mode::{starting_handles, DbMode};
use crate::error::{check_as, Cause, Error, Result};
use crate::native_functions::{vm_options, NativeFunctions};
use crate::transaction_context::TransactionContext;
use psibase as nt;
use psibase::{AccountNumber, CodeByHashRow, CodeRow, DbId, VMOptions};
use psizam::engine::{
    CodeKey, Compiled, EntryPoint, HostContext, Instance, InstanceLimits, ObtainError, Scope,
    ENTRY_NATIVE_BYTES_PER_BUDGET, ENTRY_NATIVE_STACK_BYTES,
};
use std::cell::{Cell, RefCell};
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
    /// The cache the code was compiled by and its instance is made by: the
    /// thread's, or for the code of a transaction's claim and of a
    /// service's question the cache of the engines that count a claim's
    /// gas (`WasmCache::claims`).
    cache: crate::vm_engine::WasmCache,
    /// In a counted run of verify code: how many 64 KiB pages of this
    /// code's instance the run has paid for. The pages its memory is made
    /// with are drawn before the instance is made (`new`), those it grows
    /// by at its next call to the node (`pay_grown_at_call`) and when the
    /// entry that grew it ends (`pay_grown`).
    pages_paid: Cell<u64>,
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

/// The texts of doc/consensus/claims-build.md, H.3: a transaction's claim
/// names its checker by the hash of its code.
pub const CLAIM_NAMES_NO_CODE: &str = "a transaction's claim names no code";
pub const CLAIM_CODE_NOT_HELD: &str = "the claim names code this chain does not hold";
pub const CLAIM_NOT_ACCEPTED: &str = "the claim's code did not accept the proof";
pub const VERIFY_CALLS_NOT_HELD: &str = "verify code calls code this chain does not hold";
/// The texts of 5.3 and 5.4 of the same notes, for a producer's claim: the
/// hash it names is not in the list the check was handed (P1), and listed
/// code calls a hash that is not (C1). Each is asked of the list before
/// the store is.
pub const CLAIM_CODE_NOT_LISTED: &str = "a producer's claim names code the consensus does not list";
pub const LISTED_CALLS_NOT_LISTED: &str = "listed verify code calls code that is not listed";
/// P2, and the same for a callee: the list has the hash and the state the
/// check was handed has no code of it. The node's own failure, which says
/// nothing of a signature: an auth state is made from headers that carried
/// the code.
pub const LISTED_CODE_NOT_IN_STATE: &str =
    "the state a producer's claim is checked on holds no code of a hash its list has";
/// The text of doc/consensus/tail-calls.md, section 1: code that is named
/// by its hash (the code a claim names, code that such code calls, the
/// code a service asks to check a claim) has a tail-call instruction in it.
pub const CODE_BY_HASH_HAS_TAIL_CALL: &str = "code named by its hash has a tail call: \
    it is run by the rules of code version 0, which have none";

/// WHAT NAMES THE CODE A RUN ENTERS (claims-build.md, H.5, "The key of a
/// run's instances"): an account's number for code named by an account,
/// the 32-byte hash for code named by its hash. A run keeps one instance
/// for each, and whatever else it keeps for each code it entered, under
/// this. The two kinds never share a key: code named by its hash has no
/// account, and it shares no instance with an account that holds code of
/// that very hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Named {
    Account(AccountNumber),
    Hash(psibase::Checksum256),
}

/// THE CODE A HASH NAMES (claims-build.md, H.3): the first row of stored
/// code, in the order of the keys, whose key is table 3, the hash and
/// `vmType` 0. What is given is the version that row is stored under, the
/// key's last byte, which decides nothing but where the bytes are read.
/// `None`: the state holds no code of that hash. It is read from the
/// state every time, so that a node which has the module compiled and one
/// which has not agree. No value is copied.
pub fn code_of_hash(database: &Database, hash: &psibase::Checksum256) -> Result<Option<u8>> {
    // table 3, the hash, vmType 0: every version of this code that the
    // chain runs, the lowest first
    let mut versions = psio::to_key(&nt::code_by_hash_key(hash, 0, 0));
    versions.pop();
    let found = database.kv_greater_equal_key(DbId::Native, &versions, versions.len())?;
    // (a key of this table is the matched bytes and the version's one)
    Ok(found
        .filter(|key| key.len() == versions.len() + 1)
        .map(|key| key[versions.len()]))
}

/// V1 and V3 for the code a transaction's claim names, with the claim's
/// texts: made before the code is run and also where nothing is run (a
/// node-local pre-check stood for the run).
pub fn check_claimed_code(database: &Database, named: &psibase::Checksum256) -> Result<()> {
    check_as(*named != [0u8; 32], Cause::Code, CLAIM_NAMES_NO_CODE)?;
    check_as(
        code_of_hash(database, named)?.is_some(),
        Cause::Code,
        CLAIM_CODE_NOT_HELD,
    )
}

/// C++ `ExecutionContextImpl::getCode`: which code runs for an account, and
/// the database its record is in; then the version its stored row is
/// under, which for an account is the row's own.
///
/// CODE NAMED BY ITS HASH (claims-build.md, H.3, H.5) has no account and
/// no flag: the row it runs by is made up here, with no number, and with
/// `vmVersion` 0, the strict profile, whatever version its row was stored
/// under. It is judged by the rules of that version too, where it is
/// loaded ([`ExecutionContext::new`]): bytes with a tail call in them are
/// refused, though a row of version 2 holds them
/// (doc/consensus/tail-calls.md, section 1).
///
/// IN THE LISTED MODE THE LIST IS ASKED BEFORE THE STORE (5.3, P1; 5.4,
/// C1), for the code of a producer's claim and for every code it calls,
/// whatever state the check was handed: where the list lacks the hash the
/// signature is refused, in the words of each. The list has it and the
/// state has no code of it: the node's own failure (P2).
fn get_code(tc: &TransactionContext, named: Named, called: bool) -> Result<(CodeRow, DbId, u8)> {
    let database = &tc.block_context.db;
    let service = match named {
        Named::Account(service) => {
            // (no entry of a verify run names an account: each takes the
            // hash out of its action, by the library's one function. This
            // is the lock behind them.)
            check_as(
                !tc.db_mode.get().verify_only,
                Cause::Node,
                psibase::BY_HASH_HAS_SERVICE_0,
            )?;
            service
        }
        Named::Hash(code_hash) => {
            let stored_version = if tc.db_mode.get().verify_listed {
                check_as(
                    tc.lists(&code_hash),
                    Cause::Refused,
                    if called {
                        LISTED_CALLS_NOT_LISTED
                    } else {
                        CLAIM_CODE_NOT_LISTED
                    },
                )?;
                code_of_hash(database, &code_hash)?
                    .ok_or_else(|| Error::Engine(LISTED_CODE_NOT_IN_STATE.to_string()))?
            } else {
                // (the code a claim names was looked for before this,
                // with the claim's text: what is not held here is code it
                // calls)
                code_of_hash(database, &code_hash)?
                    .ok_or_else(|| Error::caused(Cause::Code, VERIFY_CALLS_NOT_HELD))?
            };
            let code = CodeRow {
                codeNum: AccountNumber::default(),
                flags: 0,
                codeHash: code_hash,
                vmType: 0,
                vmVersion: 0,
            };
            return Ok((code, DbId::Native, stored_version));
        }
    };
    if tc.db_mode.get().is_subjective {
        // Check subjective first, then objective
        let ca = database.kv_get::<CodeRow, _>(DbId::NativeSubjective, &nt::code_key(service))?;
        if let Some(mut ca) = ca {
            if ca.codeHash != [0u8; 32] {
                ca.flags &= CodeRow::LOCAL_SERVICE_FLAGS;
                ca.flags |= IS_LOCAL;
                let version = ca.vmVersion;
                return Ok((ca, DbId::NativeSubjective, version));
            }
        }
    }
    // Use objective service
    let ca = database.kv_get::<CodeRow, _>(DbId::Native, &nt::code_key(service))?;
    let Some(mut ca) = ca else {
        return Err(Error::caused(
            Cause::Code,
            format!("unknown service account: {service}"),
        ));
    };
    check_as(
        ca.codeHash != [0u8; 32],
        Cause::Code,
        "service account has no code",
    )?;
    ca.flags &= CodeRow::CHAIN_SERVICE_FLAGS;
    let version = ca.vmVersion;
    Ok((ca, DbId::Native, version))
}

/// THE STACK SETTING OF A SET OF LIMITS, against the engine. The engine's
/// limit of the native stack is of one entry into a service, and the
/// budget has to be what runs out first: 8 native bytes for a byte of
/// budget within 128 MiB, under every code version
/// (doc/consensus/tail-calls.md, section 5). That says `max_stack_bytes`
/// is at most 16 MiB, which the ceiling of that limit says already
/// wherever a row of limits comes into a state a node holds: a block's
/// write of it, a row of a state delta, the state of a snapshot file
/// (doc/consensus/claims-build.md, 4.3, "Where limits are held"). So this
/// refuses only a row put into a state by hand: a second guard.
///
/// It reads the limits and constants of the engine, and no byte of any
/// code. It is asked where a code is about to be loaded
/// ([`ExecutionContext::new`]), and of the limits for proofs once for a
/// transaction with claims before any code of a claim is looked for
/// (`BlockContext::before_runs`, B2a), by every kind of node.
pub fn check_stack_setting(options: &VMOptions) -> Result<()> {
    check_as(
        u64::from(options.max_stack_bytes) * ENTRY_NATIVE_BYTES_PER_BUDGET
            <= ENTRY_NATIVE_STACK_BYTES,
        Cause::Node,
        "max_stack_bytes is larger than the wasmtime engine's native stack allows",
    )
}

/// WHAT THE FIRST STAGE OF ADMISSION SAYS OF A SET OF LIMITS, FOR CODE
/// NAMED BY ITS HASH: the stage that reads the limits and no byte of any
/// module (`psizam::admission::check_configuration`), by the rules of
/// code version 0, which every code named by its hash is judged by. (It is
/// not all that limits can refuse a code for: the later stages hold a
/// module's declarations to the limits, and read the module.) It
/// says that `max_pages` is at most the 65,536 pages a memory of 32-bit
/// addresses has, and that `max_stack_bytes` fits a signed 32-bit number
/// (which [`check_stack_setting`] says already, and more). A block's write
/// of a chain's limits is held to both, and so is every other way a row
/// of limits comes into a state a node holds (a row of a state delta, the
/// state of a snapshot file: 4.3, "Where limits are held"). So this
/// refuses only a row put into a state by hand: a second guard.
///
/// Admission asks it of whatever limits a code is admitted under, where
/// the code is loaded, in these words. Of the limits for proofs it is
/// asked once for a transaction with claims before any code of a claim is
/// looked for (`BlockContext::before_runs`, B2c), by every kind of node.
pub fn check_limits_admit_code_by_hash(options: &VMOptions) -> Result<()> {
    psizam::admission::check_configuration(&vm_options(options), 0)
        .map(|_| ())
        .map_err(|refusal| Error::caused(Cause::Code, refusal.to_string()))
}

impl ExecutionContext {
    /// C++ `ExecutionContextImpl`'s constructor: finds the code and its
    /// compiled module. Nothing runs.
    ///
    /// `called`: in a verify run, the code is one the code that was named
    /// called (for a transaction's claim it draws its `setup` from the
    /// run, below).
    pub fn new(
        tc: &Rc<TransactionContext>,
        options: &VMOptions,
        named: Named,
        called: bool,
    ) -> Result<Rc<ExecutionContext>> {
        let database = &tc.block_context.db;
        let (code, db, stored_version) = get_code(tc, named, called)?;
        // The code itself is read only to compile it. The record must
        // still exist, so that a node with the module cached and one
        // without agree.
        let code_key = nt::code_by_hash_key(&code.codeHash, code.vmType, stored_version);
        check_as(
            database.kv_contains(db, &psio::to_key(&code_key))?,
            Cause::Code,
            "service code record is missing",
        )?;
        check_as(code.vmType == 0, Cause::Code, "vmType is not 0")?;
        // The version a service was deployed under selects the execution
        // policy its code keeps until it is next deployed.
        check_as(
            psizam::admission::FloatProfile::of_vm_version(code.vmVersion).is_some(),
            Cause::Code,
            "vmVersion is not supported",
        )?;
        check_stack_setting(options)?;

        let vm_options = vm_options(options);
        let by_hash = matches!(named, Named::Hash(_));
        // The code of a transaction's claim and of a service's question;
        // not listed code, which runs on the thread's engines until the
        // step that counts it (5.3, "Which profile").
        let counted = tc.db_mode.get().verify_by_hash();
        let key = CodeKey::new(code.codeHash.into(), &vm_options, code.vmVersion);
        // THE CODE OF A TRANSACTION'S CLAIM RUNS COUNTED, WHOEVER ASKED
        // (doc/consensus/claims-build.md, 4.4): on the engines that count a
        // claim's gas, where a run has the gas it was given and no other.
        let cache = &if counted {
            tc.block_context.system_context.wasm_cache.claims()?
        } else {
            tc.block_context.system_context.wasm_cache.clone()
        };
        let draws = tc.claim_draws.get().filter(|_| counted);
        if let (Some(draws), true) = (draws, called) {
            // A CODE THE RUN CALLS DRAWS `setup` the first time the check
            // enters it (4.1): here, after the code was found (V2, V3) and
            // before it is loaded. A run that cannot pay is over its
            // budget, and nothing is loaded for it.
            tc.claim_called.set(tc.claim_called.get() + 1);
            // (which code it is, by its hash: a node's own pre-check
            // remembers the run by them, 4.5)
            tc.claim_called_codes.borrow_mut().push(code.codeHash);
            tc.draw(u128::from(draws.setup))?;
        }
        let compiled = match cache.get(&key) {
            Some(compiled) => compiled,
            None => {
                if cache.defers() {
                    // This thread does not stop to load a module (plan
                    // T32): the run goes to a thread that does. THE
                    // NODE'S OWN FAILURE, AND OF THAT KIND: it says
                    // nothing of the code or of a block, so a block's
                    // door would leave a block untaken for it and not
                    // mark it invalid (doc/consensus/claims-build.md,
                    // 4.3, line 15 of the list). No thread that executes
                    // a block has a cache that defers: that is the first
                    // guard, this kind the second.
                    return Err(Error::Engine(
                        crate::vm_engine::MODULE_ELSEWHERE.to_string(),
                    ));
                }
                // Loading or compiling the code is not billed to the
                // transaction (no watchdog here). The limits may have
                // changed since the code was stored: it is admitted again
                // before it is compiled.
                // (C++ `BillingPause`)
                let load_began = std::time::Instant::now();
                let compiled = tc
                    .unbilled(|| {
                        cache.obtain(&key, &vm_options, Scope::Local, || -> Result<Vec<u8>> {
                            let row = database.kv_get::<CodeByHashRow, _>(db, &code_key)?;
                            let Some(row) = row else {
                                return Err(Error::caused(
                                    Cause::Code,
                                    "service code record is missing",
                                ));
                            };
                            // TransactionContext::codeNotCompiled: whether this
                            // run compiles here, waits or does not go on is the
                            // node's rule; this node compiles here.
                            tc.code_not_compiled(&code.codeHash, code.vmVersion)?;
                            // The row holds the module compressed; it was
                            // held to its stated size when it was written.
                            crate::native_functions::stored_code_module(&row.code, row.inflatedSize)
                        })
                    })
                    .map_err(|e| match e {
                        ObtainError::Code(error) => error,
                        // Code named by its hash is judged by the rules of
                        // version 0: that is the version of `key`, whatever
                        // version the row is stored under. The judging is
                        // admission's, made before a compiler is given the
                        // bytes, and its refusal of a tail call is said in
                        // the rule's own words (doc/consensus/tail-calls.md,
                        // section 1). A module compiled for version 2 is
                        // under another key and is never what is found here.
                        ObtainError::Refused(refusal)
                            if by_hash && refusal.is_for_a_tail_call() =>
                        {
                            Error::caused(Cause::Code, CODE_BY_HASH_HAS_TAIL_CALL)
                        }
                        other => Error::caused(Cause::Code, other.to_string()),
                    })?;
                cache.add(&key, &compiled);
                // (measured: a thread that is the writer of the node-local
                // root while it loads a module keeps every section of the
                // node waiting, `section_stats.rs`)
                tc.block_context
                    .system_context
                    .shared_database
                    .note_module_load(load_began.elapsed());
                compiled
            }
        };
        // THE PAGES AN INSTANCE IS MADE WITH ARE PAID BEFORE IT IS MADE
        // (4.1, "Memory"): for each 64 KiB page the module's memory
        // declares, the chain's page, drawn from the run here, before a
        // byte of a data segment is copied and before anything runs. The
        // number is the module's own, the same on every host.
        let pages = compiled.module.memory_pages();
        if let Some(draws) = draws {
            tc.claim_pages.set(tc.claim_pages.get() + pages);
            tc.draw(u128::from(pages) * u128::from(draws.page))?;
        }
        Ok(Rc::new_cyclic(|this| ExecutionContext {
            transaction_context: Rc::downgrade(tc),
            code,
            vm_options,
            key,
            compiled,
            cache: cache.clone(),
            pages_paid: Cell::new(pages),
            instance: RefCell::new(None),
            active: Cell::new(std::ptr::null_mut()),
            initializing: Cell::new(false),
            this: this.clone(),
        }))
    }

    /// The host object of a new instance. `db_mode` is the run mode the
    /// instance is made in: `run` gives it, which holds the context.
    fn host(&self, db_mode: DbMode) -> NativeFunctions {
        NativeFunctions {
            transaction_context: self.transaction_context.clone(),
            execution_context: self.this.clone(),
            code: self.code.clone(),
            act_stack: Vec::new(),
            result_key: Vec::new(),
            result_value: Vec::new(),
            // The two handles a service starts with, there before the
            // module's start function runs (`db_mode::starting_handles`)
            buckets: BucketSet::starting_with(starting_handles(self.code.codeNum, &db_mode)),
            in_alloc: false,
            claim_gas: self.cache.is_for_claims(),
            index_service: db_mode.index.is_some(),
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
    ) -> (ActionContext, Result<()>) {
        let started = tc.tracing.then(std::time::Instant::now);
        let stack = tc.remaining_stack.get();
        // What the entry is given (`doc/consensus/host-api.md`, section 3):
        // an action's three words, and its arguments where the instance's
        // `psibase_alloc` makes room for them. x-http's `recv` and
        // `close` take their bytes the same way. A code is entered by an
        // entry point and by nothing else: no export is entered by a name
        // given as text.
        let words = [
            ac.action.sender.value,
            ac.action.service.value,
            ac.action.method.value,
        ];
        let service = ac.action.service.value;
        // The bytes are read out before the instance runs: the action
        // context is the instance's while it does.
        let args: Vec<u8> = ac.action.rawData.to_vec();
        let index_service = tc.db_mode.get().index.is_some();
        // What the instance is given for this entry: what the run has left,
        // where it is counted. ON THE ENGINES THAT COUNT A CLAIM'S GAS A RUN
        // THAT STATES NO AMOUNT HAS NONE: not what an earlier run left in
        // the instance (the engine makes an instance with none).
        let given = || {
            tc.fuel
                .get()
                .or_else(|| self.cache.is_for_claims().then_some(0))
        };
        let enter_instance = |instance: &mut Instance<NativeFunctions>| {
            let ptr = if args.is_empty() {
                0
            } else {
                if !instance.has_entry(EntryPoint::Alloc) {
                    return Err(no_alloc());
                }
                // An index service pays for the bytes of its action
                // as it is given them (`index_gas::HOST_BYTE` each),
                // as it pays for the bytes of any answer.
                // (a thread that counts no gas has no fuel set)
                if let (true, Some(left)) =
                    (index_service && tc.fuel.get().is_some(), instance.fuel())
                {
                    let cost = (args.len() as u64).saturating_mul(crate::index_gas::HOST_BYTE);
                    instance.set_fuel(left.saturating_sub(cost));
                    if left < cost {
                        return Err(out_of_gas());
                    }
                }
                let ptr = instance.alloc(args.len() as u32)?;
                placed(instance.memory_mut(), ptr, &args)?;
                ptr
            };
            instance.enter(entry, &entry_args(entry, words, ptr, args.len()))
        };

        let active = self.active.get();
        let (mut ac, outcome) = if !active.is_null() {
            // The service is re-entered while one of its calls is suspended
            // in a host function.
            if self.initializing.get() {
                // Refused, with this text in both nodes
                // (doc/consensus/host-api.md, section 9).
                return (
                    ac,
                    Err(Error::caused(
                        Cause::Code,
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
            // The instance entered again is the one whose call is
            // suspended. In a run that is counted its gas went with that
            // call (`call_impl`): it is given what the run has left, and
            // what it leaves is the run's.
            if let Some(fuel) = given() {
                cx.set_fuel(fuel);
            }
            let outcome = cx.run(stack, |cx| {
                let ptr = if args.is_empty() {
                    0
                } else {
                    if !cx.has_entry(EntryPoint::Alloc) {
                        return Err(no_alloc());
                    }
                    // (the stack `run` set is the callee's whole
                    // budget: the entry's one charge covers this)
                    let ptr = enter_alloc(cx, args.len() as u32)?;
                    let mut memory = cx.memory();
                    memory
                        .copy_to(
                            psizam::engine::Span {
                                ptr,
                                len: args.len() as u32,
                            },
                            &args,
                        )
                        .map_err(|_| outside_memory())?;
                    ptr
                };
                cx.enter(entry, &entry_args(entry, words, ptr, args.len()))
            });
            if tc.fuel.get().is_some() {
                tc.fuel.set(cx.fuel());
            }
            let refused = cx.grows().refused;
            cx.grown_paid();
            let outcome =
                self.pay_grown(tc, cx.memory_size(), refused, outcome.map_err(Error::from));
            self.active.set(active);
            let ac = cx.host_mut().act_stack.pop().expect("pushed above");
            (ac, outcome)
        } else {
            let mut guard = self.instance.borrow_mut();
            match guard.as_mut() {
                Some(instance) => {
                    instance.host_mut().act_stack.push(ac);
                    if let Some(fuel) = given() {
                        instance.set_fuel(fuel);
                    }
                    let outcome = instance.run(stack, enter_instance);
                    if tc.fuel.get().is_some() {
                        tc.fuel.set(instance.fuel());
                    }
                    let refused = instance.grows().refused;
                    instance.grown_paid();
                    let outcome = self.pay_grown(
                        tc,
                        instance.memory().len(),
                        refused,
                        outcome.map_err(Error::from),
                    );
                    let ac = instance.host_mut().act_stack.pop().expect("pushed above");
                    (ac, outcome)
                }
                None => {
                    // init: instantiate, the module's start function, the
                    // `start` export, then the entry point.
                    let cache = &self.cache;
                    // Nothing runs while the instance is made (the start
                    // function is held back), so the host object gets the
                    // action once the instance exists.
                    let instantiate_began = std::time::Instant::now();
                    let created = cache.instantiate(
                        &self.key,
                        &self.compiled,
                        || self.host(tc.db_mode.get()),
                        InstanceLimits::of(&self.vm_options),
                    );
                    let instantiated = instantiate_began.elapsed();
                    tc.instantiate_time
                        .set(tc.instantiate_time.get() + instantiated);
                    tc.block_context
                        .system_context
                        .shared_database
                        .note_instantiation(instantiated);
                    match created {
                        Err(e) => (ac, Err(Error::from(e))),
                        Ok(mut instance) => {
                            tc.watch_instance(&mut instance);
                            // THE ORDER (doc/consensus/claims-build.md,
                            // 4.4): the instance is made, THEN given the
                            // gas, and only then does anything of the
                            // module run (`init`: the function its start
                            // section names, its `start` export). What a
                            // module runs while it starts is the action's
                            // too, and code that never ends there stops
                            // when the gas is used. What the engine counted
                            // while it made the instance is thrown away
                            // here: it is in no count.
                            //
                            // WHERE THE RUN PAYS FOR MEMORY BY THE PAGE,
                            // EVERY GROW OF THE INSTANCE IS HELD TO THE
                            // GAS OF THE RUN, AT THE GROW (4.1, "Memory"):
                            // set before the gas, so that the gate has
                            // what the run has left from its first
                            // operator on.
                            if let Some(draws) = self.page_draws(tc) {
                                instance.gate_grows(draws.page);
                            }
                            if let Some(fuel) = given() {
                                instance.set_fuel(fuel);
                            }
                            instance.host_mut().act_stack.push(ac);
                            self.initializing.set(true);
                            let init_began = std::time::Instant::now();
                            let mut outcome = instance.init(stack, service);
                            tc.start_time
                                .set(tc.start_time.get() + init_began.elapsed());
                            self.initializing.set(false);
                            let initialized = outcome.is_ok();
                            if initialized {
                                outcome = enter_instance(&mut instance);
                            }
                            if tc.fuel.get().is_some() {
                                tc.fuel.set(instance.fuel());
                            }
                            let refused = instance.grows().refused;
                            instance.grown_paid();
                            let outcome = self.pay_grown(
                                tc,
                                instance.memory().len(),
                                refused,
                                outcome.map_err(Error::from),
                            );
                            let ac = instance.host_mut().act_stack.pop().expect("pushed above");
                            if initialized {
                                *guard = Some(instance);
                            }
                            (ac, outcome)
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

    /// What the node draws for a page of this code's instance, where its
    /// run is one that pays for memory by the page.
    fn page_draws(
        &self,
        tc: &TransactionContext,
    ) -> Option<crate::transaction_context::ClaimDraws> {
        tc.claim_draws.get().filter(|_| self.cache.is_for_claims())
    }

    /// The pages the instance's memory has now beyond those the run has
    /// paid for, which are from here on taken as paid: how many.
    fn grown(&self, tc: &TransactionContext, memory_bytes: usize) -> u64 {
        let pages = (memory_bytes as u64).div_ceil(psizam::engine::claim_draws::PAGE_BYTES);
        let paid = self.pages_paid.get();
        if pages <= paid {
            return 0;
        }
        self.pages_paid.set(pages);
        tc.claim_pages.set(tc.claim_pages.get() + (pages - paid));
        pages - paid
    }

    /// THE PAGES AN ENTRY GREW THE MEMORY BY ARE PAID WHEN THE ENTRY ENDS
    /// (doc/consensus/claims-build.md, 4.1, "Memory"), however it ended,
    /// where they were not paid before (`pay_grown_at_call`): for each 64
    /// KiB page the instance's memory has now beyond those the run has
    /// paid for, the chain's page, drawn from what the run has left. A
    /// memory does not shrink, so its size at the end is the most it had.
    /// A run that cannot pay is over its budget, whatever else the entry
    /// did.
    ///
    /// THE DRAW IS NOT MADE AT THE `memory.grow` ITSELF: the engine's own
    /// charge for a page is taken before or after the grow by what its
    /// compiler sees of the operand (4.1), and its limiter, which is asked
    /// at every grow, is handed no store and cannot reach the gas. What
    /// the limiter is given instead is what the run had left when the
    /// node last set or charged the instance's gas
    /// (`Instance::gate_grows`): A GROW THAT DOES NOT COVER ENDS THE RUN
    /// AT THE GROW, before anything is mapped, and `refused` says so
    /// here: the run is over its budget. The size is read from the
    /// instance, which hangs on no host; the total a run is held to is
    /// the same wherever the draw is made.
    ///
    /// `outcome`: what the entry ended with; `memory_bytes`: the size of
    /// the instance's memory now. Called after what the instance left is
    /// in the context's `fuel`.
    fn pay_grown(
        &self,
        tc: &TransactionContext,
        memory_bytes: usize,
        refused: bool,
        outcome: Result<()>,
    ) -> Result<()> {
        let Some(draws) = self.page_draws(tc) else {
            return outcome;
        };
        let grown = self.grown(tc, memory_bytes);
        if refused {
            // (as `TransactionContext::draw` leaves a run that cannot pay)
            tc.fuel.set(Some(0));
            tc.service_abort.set(false);
            return Err(crate::transaction_context::run_over());
        }
        if grown == 0 {
            return outcome;
        }
        tc.draw(u128::from(grown) * u128::from(draws.page))
            .and(outcome)
    }

    /// THE PAGES AN INSTANCE GREW BY ARE PAID AT ITS NEXT CALL TO THE NODE
    /// (4.1, "Memory"), before the call is charged or looked at: so what
    /// the call does is done on gas that has paid for them, and a code the
    /// call enters is given what is left after them. While an instance
    /// runs the gas is the instance's: the draw is from there. A run that
    /// cannot pay has none from here on and is over its budget.
    pub(crate) fn pay_grown_at_call(
        &self,
        tc: &TransactionContext,
        cx: &mut HostContext<'_, NativeFunctions>,
    ) -> Result<()> {
        let Some(draws) = self.page_draws(tc) else {
            return Ok(());
        };
        let grown = self.grown(tc, cx.memory_size());
        if grown == 0 {
            return Ok(());
        }
        cx.grown_paid();
        let price = u128::from(grown) * u128::from(draws.page);
        match u64::try_from(price) {
            Ok(price) if cx.charge_gas(price) => Ok(()),
            _ => {
                cx.set_fuel(0);
                Err(crate::transaction_context::run_over())
            }
        }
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
        self.run(tc, ac, EntryPoint::ProcessTransaction)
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
                Err(Error::caused(
                    Cause::Refused,
                    "on-chain service cannot sudo when calling a node-local service",
                )),
            )
        } else {
            self.run(tc, ac, EntryPoint::Called)
        };
        self.on_transfer_control(tc);
        result
    }

    pub fn exec_serve(
        &self,
        tc: &TransactionContext,
        ac: ActionContext,
    ) -> (ActionContext, Result<()>) {
        self.run(tc, ac, EntryPoint::Serve)
    }

    /// A socket's message or its end (`TransactionContext::exec_export`,
    /// which takes no other entry point and is this function's one
    /// caller: it is the crate's own): entered as every entry point is,
    /// with the action's bytes where `psibase_alloc` placed them.
    pub(crate) fn exec_export(
        &self,
        tc: &TransactionContext,
        ac: ActionContext,
        entry: EntryPoint,
    ) -> (ActionContext, Result<()>) {
        self.run(tc, ac, entry)
    }
}

/// The arguments of an entry point: `called` takes the action's three
/// words and where its arguments are; the others only where their bytes
/// are.
fn entry_args(entry: EntryPoint, words: [u64; 3], ptr: u32, len: usize) -> Vec<u64> {
    match entry {
        EntryPoint::Called => vec![words[0], words[1], words[2], u64::from(ptr), len as u64],
        _ => vec![u64::from(ptr), len as u64],
    }
}

/// A service that is to take arguments has no `psibase_alloc`.
fn no_alloc() -> psizam::engine::CallError {
    psizam::engine::CallError::NoExport("no callable export named psibase_alloc".into())
}

/// What `psibase_alloc` returned does not lie inside the instance's memory.
fn out_of_gas() -> psizam::engine::CallError {
    psizam::engine::CallError::Host(psizam::engine::HostError::new(Error::caused(
        Cause::Gas,
        "the event is out of gas",
    )))
}

fn outside_memory() -> psizam::engine::CallError {
    psizam::engine::CallError::Host(psizam::engine::HostError::new(Error::caused(
        Cause::Alloc,
        "psibase_alloc returned a range outside the memory",
    )))
}

/// Copies `bytes` to `ptr` of an instance's memory, which must hold them.
fn placed(
    memory: &mut [u8],
    ptr: u32,
    bytes: &[u8],
) -> std::result::Result<(), psizam::engine::CallError> {
    let start = ptr as usize;
    let room = start
        .checked_add(bytes.len())
        .and_then(|end| memory.get_mut(start..end));
    match room {
        Some(room) => {
            room.copy_from_slice(bytes);
            Ok(())
        }
        None => Err(outside_memory()),
    }
}

/// `psibase_alloc` of the instance a host function is suspended in, for
/// the arguments of an entry into it: the stack is the one the entry runs
/// on, already set.
fn enter_alloc(
    cx: &mut psizam::engine::HostContext<'_, NativeFunctions>,
    size: u32,
) -> std::result::Result<u32, psizam::engine::CallError> {
    cx.alloc_on_this_stack(size)
}
