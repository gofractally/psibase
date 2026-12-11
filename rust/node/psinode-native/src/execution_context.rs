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

/// C++ `ExecutionContextImpl::getCode`: which code runs for an account, and
/// the database its record is in.
fn get_code(tc: &TransactionContext, service: AccountNumber) -> Result<(CodeRow, DbId)> {
    let database = &tc.block_context.db;
    if tc.db_mode.get().is_subjective {
        // Check subjective first, then objective
        let ca = database.kv_get::<CodeRow, _>(DbId::NativeSubjective, &nt::code_key(service))?;
        if let Some(mut ca) = ca {
            if ca.codeHash != [0u8; 32] {
                ca.flags &= CodeRow::LOCAL_SERVICE_FLAGS;
                ca.flags |= IS_LOCAL;
                return Ok((ca, DbId::NativeSubjective));
            }
        }
    }
    // Use objective service
    let ca = database.kv_get::<CodeRow, _>(DbId::Native, &nt::code_key(service))?;
    let Some(mut ca) = ca else {
        return Err(Error::msg(format!("unknown service account: {service}")));
    };
    check(ca.codeHash != [0u8; 32], "service account has no code")?;
    ca.flags &= CodeRow::CHAIN_SERVICE_FLAGS;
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
        let (mut code, db) = get_code(tc, service)?;
        // The code itself is read only to compile it. The record must
        // still exist, so that a node with the module cached and one
        // without agree.
        let code_key = nt::code_by_hash_key(&code.codeHash, code.vmType, code.vmVersion);
        check(
            database.kv_contains(db, &psio::to_key(&code_key))?,
            "service code record is missing",
        )?;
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
                let load_began = std::time::Instant::now();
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
                // (measured: a thread that is the writer of the node-local
                // root while it loads a module keeps every section of the
                // node waiting, `section_stats.rs`)
                tc.block_context.system_context.shared_database.note_module_load(load_began.elapsed());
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
            index_service: self
                .transaction_context
                .upgrade()
                .is_some_and(|tc| tc.db_mode.get().index.is_some()),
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
                    if let Some(fuel) = tc.fuel.get() {
                        instance.set_fuel(fuel);
                    }
                    let outcome = instance.run(stack, enter_instance);
                    if tc.fuel.get().is_some() {
                        tc.fuel.set(instance.fuel());
                    }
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
                    let instantiate_began = std::time::Instant::now();
                    let created = cache.instantiate(
                        &self.key,
                        &self.compiled,
                        || self.host(),
                        InstanceLimits::of(&self.vm_options),
                    );
                    let instantiated = instantiate_began.elapsed();
                    tc.instantiate_time.set(tc.instantiate_time.get() + instantiated);
                    tc.block_context.system_context.shared_database.note_instantiation(instantiated);
                    match created {
                        Err(e) => (ac, Err(Error::from(e))),
                        Ok(mut instance) => {
                            tc.watch_instance(&mut instance);
                            if let Some(fuel) = tc.fuel.get() {
                                // (the module's start function and its
                                // `start` export are the action's too)
                                instance.set_fuel(fuel);
                            }
                            instance.host_mut().act_stack.push(ac);
                            self.initializing.set(true);
                            let init_began = std::time::Instant::now();
                            let mut outcome = instance.init(stack, a);
                            tc.start_time.set(tc.start_time.get() + init_began.elapsed());
                            self.initializing.set(false);
                            let initialized = outcome.is_ok();
                            if initialized {
                                outcome = enter_instance(&mut instance);
                            }
                            if tc.fuel.get().is_some() {
                                tc.fuel.set(instance.fuel());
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
