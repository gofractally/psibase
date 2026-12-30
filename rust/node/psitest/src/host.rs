//! The tester's host functions (module `psibase`):
//! `programs/psitest/main.cpp:1475-2018`, registered at `:2033-2060`.
//!
//! The databases functions take a chain handle and a database number, not
//! a `KvHandle`. `runAction`, `pushTransaction` and `httpRequest` leave
//! their answer in the result buffer, which `getResult` reads.
//!
//! How a function fails: an `Err` of [`Fail::Std`] is a C++ exception that
//! reaches `main` ("std::exception: ..."): it ends the test process. A
//! failure of what the test asked a chain to run is not that: it is in the
//! trace the function returns.

use crate::chain::{log_serve, log_transaction, HttpSocket, QueryTimes, RequestInfo, TestChain};
use crate::logger::TransactionScope;
use crate::state::{
    check_pointer, check_span, fail, memory_and_state, memory_size, native, put_u32, slice,
    slice_mut, std_fail, Fail, HostResult, State,
};
use crate::wasi;
use psibase::{
    AccountNumber, Action, BlockTime, Checksum256, DbId, HttpRequest, MethodNumber, RunMode,
    SignedTransaction, TransactionTrace,
};
use psinode_native::action_context::empty_action_trace;
use psinode_native::block_context::{BlockContext, StatedGas};
use psinode_native::db_mode::DbMode;
use psinode_native::error::Error;
use psinode_native::socket::Socket;
use psinode_native::transaction_context::TransactionContext;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::rc::Rc;
use std::time::Instant;
use wasmtime::{Caller, Linker};

const ERRNO_AGAIN: u32 = 6;
const ERRNO_BADF: u32 = 8;

const RIGHTS_FD_READ: u64 = 2;
const RIGHTS_FD_WRITE: u64 = 64;
const OFLAGS_CREAT: u32 = 1;
const OFLAGS_EXCL: u32 = 4;
const OFLAGS_TRUNC: u32 = 8;

/// `assert_chain`
fn chain_of(state: &mut State, chain: u32) -> HostResult<&mut TestChain> {
    match state.chains.get_mut(chain as usize) {
        Some(Some(chain)) => Ok(chain),
        _ => std_fail("chain does not exist or was destroyed"),
    }
}

fn add_chain(state: &mut State, chain: TestChain) -> u32 {
    state.chains.push(Some(Box::new(chain)));
    (state.chains.len() - 1) as u32
}

/// Whether reads and writes of `db` go through a subjective section the
/// call opens and commits itself (`ScopedCheckoutSubjective`).
enum Access {
    Plain(DbId),
    Section(DbId),
}

/// `getDbRead`
fn db_read(db: u32) -> HostResult<Access> {
    match DbId::from_u32(db) {
        Some(
            id @ (DbId::Service
            | DbId::Native
            | DbId::WriteOnly
            | DbId::BlockLog
            | DbId::BlockProof
            | DbId::PrevAuthServices
            // The `events` databases of index threads 1 to 3, by their
            // numbers (16 and the thread). A test reads them; only an
            // index service writes them.
            | DbId::Events1
            | DbId::Events2
            | DbId::Events3),
        ) => Ok(Access::Plain(id)),
        Some(
            id @ (DbId::Subjective | DbId::NativeSubjective | DbId::Session | DbId::NativeSession),
        ) => Ok(Access::Section(id)),
        _ => std_fail("may not read this db, or must use another intrinsic"),
    }
}

const WRITE_WHILE_BUILDING: &str = "may not write this db while building a block";

/// `getDbWrite`
fn db_write(chain: &TestChain, db: u32) -> HostResult<Access> {
    match DbId::from_u32(db) {
        Some(id @ (DbId::Service | DbId::Native | DbId::PrevAuthServices)) => {
            if chain.block_context.is_some() {
                return std_fail(WRITE_WHILE_BUILDING);
            }
            Ok(Access::Plain(id))
        }
        Some(
            id @ (DbId::Subjective | DbId::NativeSubjective | DbId::Session | DbId::NativeSession),
        ) => Ok(Access::Section(id)),
        Some(id @ (DbId::WriteOnly | DbId::BlockLog | DbId::BlockProof)) => Ok(Access::Plain(id)),
        _ => std_fail("may not write this db, or must use another intrinsic"),
    }
}

/// Runs `f` on the chain's database, inside a subjective section of its
/// own if the database needs one.
fn with_db<R>(
    chain: &mut TestChain,
    access: Access,
    f: impl FnOnce(&psinode_native::db::Database, DbId) -> psinode_native::db::Result<R>,
) -> HostResult<R> {
    let tc = native(chain.native())?;
    let db = &tc.block_context.db;
    match access {
        Access::Plain(id) => native(f(db, id)),
        Access::Section(id) => {
            native(db.checkout_subjective())?;
            let result = native(f(db, id));
            let committed =
                native(db.commit_subjective_sockets(&chain.sockets, &tc.owned_sockets))?;
            if !committed {
                return std_fail("commitSubjective failure should not happen without concurrency");
            }
            result
        }
    }
}

/// `setResult(optional<span>)`
fn set_value(state: &mut State, value: Option<Vec<u8>>) -> u32 {
    state.result_key.clear();
    match value {
        Some(value) => {
            state.result_value = value;
            state.result_value.len() as u32
        }
        None => {
            state.result_value.clear();
            u32::MAX
        }
    }
}

/// `setResult(optional<KVResult>)`
fn set_key_value(state: &mut State, found: Option<psinode_native::db::KvResult>) -> u32 {
    match found {
        Some(found) => {
            state.result_key = found.key;
            state.result_value = found.value;
            state.result_value.len() as u32
        }
        None => {
            state.result_key.clear();
            state.result_value.clear();
            u32::MAX
        }
    }
}

fn set_trace(state: &mut State, trace: &TransactionTrace) -> HostResult<u32> {
    if let Some(error) = trace.error_text() {
        if std::env::var_os("PSIBASE_TESTER_TRACE_ERRORS").is_some() {
            wasi::write_stderr(format!("psitest native trace error: {error}\n").as_bytes());
        }
    }
    // Whatever a service did, the test is given a trace: one that has no
    // encoding is cut, the process goes on.
    state.result_value = trace.pack();
    state.result_key.clear();
    if state.result_value.len() > 0xffff_ffff {
        return std_fail("Transaction trace too large");
    }
    Ok(state.result_value.len() as u32)
}

fn set_error(trace: &mut TransactionTrace, error: &Error) {
    if trace.error.is_none() {
        psinode_native::error::fail_trace(trace, error);
    }
}

/// `testerRunAction`
///
/// IN THE RUN MODE `verify` THE RUN IS COUNTED AS A NODE'S OWN PRE-CHECK
/// OF A CLAIM IS (doc/consensus/claims-build.md, 4.5). The action names
/// code by its hash there, and a run of such code that is not counted has
/// no gas and ends at once (4.4). A test has what the pre-check has, a
/// claim's action and no transaction, so no budget and no pair: the run
/// is given what that one is given
/// (`TransactionContext::count_pre_check`), and one that ends over it
/// fails with the node's text for that, whatever else it did, as it does
/// in the node's run queue (`run_queue::run_action`). No other mode is
/// counted.
///
/// IN THE RUN MODE `verifyTransaction` NO ACTION IS RUN: the action's data
/// is a pushed transaction, and the claims of it are checked under the
/// budget it states by the function the node's run queue asks
/// (`run_queue::check_pushed`), with no time limit, as nothing here has
/// one. It is how a test runs the row `x-run::verify` posts.
fn run_action(
    chain: &mut TestChain,
    mode: u32,
    head: bool,
    action: Action,
) -> HostResult<TransactionTrace> {
    let run_mode = u8::try_from(mode).ok().map(RunMode);
    let checks = run_mode == Some(RunMode::VERIFY_TRANSACTION);
    let db_mode = match run_mode.map(DbMode::from) {
        // (no action is run in it: the claims run as claims do)
        _ if checks => DbMode::verify(),
        Some(Ok(db_mode)) => db_mode,
        Some(Err(text)) => return std_fail(text),
        None => return std_fail("Unknown RunMode"),
    };
    let _scope = chain.scope();
    let mut trace = TransactionTrace {
        action_traces: Vec::new(),
        error: None,
        cause: None,
    };
    let exec = |bc: &Rc<BlockContext>, trace: &mut TransactionTrace| {
        if checks {
            *trace = psinode_native::run_queue::check_pushed(bc, &action.rawData, None).0;
            return;
        }
        let tc = TransactionContext::new(bc, Rc::new(SignedTransaction::default()), db_mode);
        let counted = db_mode.verify_by_hash();
        let result = (|| -> psinode_native::error::Result<()> {
            if counted {
                tc.count_pre_check()?;
            }
            match tc.exec_non_trx_action(0, action) {
                Err(Error::Timeout) => Err(Error::Timeout),
                _ if counted && tc.claim_run().is_none() => {
                    Err(psinode_native::transaction_context::run_over())
                }
                other => other,
            }
        })();
        *trace = tc.take_trace();
        if let Err(e) = result {
            set_error(trace, &e);
        }
    };
    let result = (|| -> psinode_native::error::Result<()> {
        if head {
            let bc = BlockContext::new(&chain.sys, chain.head.clone(), chain.writer.clone(), true)?;
            bc.start(None, AccountNumber::default(), 0, 0)?;
            exec(&bc, &mut trace);
        } else {
            let bc = chain.read_block_context()?;
            exec(&bc, &mut trace);
        }
        Ok(())
    })();
    if let Err(e) = result {
        psinode_native::error::fail_trace(&mut trace, &e);
    }
    // (The C++ makes the action's trace before anything runs.)
    if trace.action_traces.is_empty() {
        trace.action_traces.push(empty_action_trace());
    }
    Ok(trace)
}

/// `testerPushTransaction`
fn push_transaction(
    chain: &mut TestChain,
    signed: SignedTransaction,
    timing: bool,
) -> HostResult<TransactionTrace> {
    let bc = native(chain.building())?;
    let _scope = chain.scope();
    let mut trace = TransactionTrace {
        action_traces: Vec::new(),
        error: None,
        cause: None,
    };
    let start_time = Instant::now();
    let id = psibase::sha256(signed.transaction.bytes());
    let result = (|| -> psinode_native::error::Result<()> {
        let proof_bc = BlockContext::new_read_only(&chain.sys, chain.revision_at_block_start()?)?;
        let time = bc.current.borrow().header.time;
        proof_bc.start(Some(time), AccountNumber::default(), 0, 0)?;
        psinode_native::error::check(
            !proof_bc.is_genesis_block.get() || signed.proofs.is_empty(),
            "Genesis block may not have proofs",
        )?;
        // (read as the check reads it)
        let claims = psinode_native::block_context::read_transaction(signed.transaction.bytes())?
            .claims
            .len();
        psinode_native::error::check(
            signed.proofs.len() == claims,
            "proofs and claims must have same size",
        )?;
        // Match node admission: objective consumers may rely on verified
        // claims. Proof time is deliberately outside objective transaction
        // timing/limits.
        // All its proofs, under its budget, as a node checks them (also
        // where it has no claim: it then states the budget 0).
        // A transaction this check refuses is told to the chain's
        // `rejectTransaction` callbacks through the block being built,
        // the one it would have run in, as a node's producer tells it
        // (`ForkDb::push_transaction_deferring`): what waits to hear of
        // the transaction hears of it (gofractally/psibase#3275).
        let checked = {
            let _transaction = TransactionScope::new(id);
            let (proof_traces, result) = proof_bc.verify_proofs(
                signed.transaction.bytes(),
                &signed.proofs,
                None,
                Some(&bc),
                &[],
                StatedGas::Held,
            );
            for proof_trace in proof_traces {
                // Who failed it is the run's to say (`fail_trace` reads the mark)
                trace.cause = proof_trace.cause;
                trace.action_traces.extend(proof_trace.action_traces);
            }
            match result {
                Ok(checked) => checked,
                Err(e) => {
                    psinode_native::error::fail_trace(&mut trace, &e);
                    log_transaction("Transaction signature verification failed", &id, &trace);
                    return Err(e);
                }
            }
        };
        let _transaction = TransactionScope::new(id);
        let (exec_trace, result) = if signed.subjectiveData.is_some() {
            bc.is_producing.set(false);
            let result = bc.replay_transaction(signed, Some(checked));
            bc.is_producing.set(true);
            result
        } else {
            bc.push_transaction_checked(signed, checked, true, true)
        };
        trace.cause = exec_trace.cause;
        trace.action_traces.extend(exec_trace.action_traces);
        match result {
            Ok(()) => {
                log_transaction("Transaction succeeded", &id, &trace);
                Ok(())
            }
            Err(e) => {
                // (Only what `exec` itself runs is logged: the two checks
                // before it leave no trace of an execution.)
                if exec_trace.error.is_some() {
                    psinode_native::error::fail_trace(&mut trace, &e);
                    log_transaction("Transaction failed", &id, &trace);
                }
                Err(e)
            }
        }
    })();
    if let Err(e) = &result {
        set_error(&mut trace, e);
    }
    if timing {
        wasi::write_stdout(
            format!(
                "psibase transaction took {} us\n",
                start_time.elapsed().as_micros()
            )
            .as_bytes(),
        );
    }
    Ok(trace)
}

/// `testerHttpRequest`
/// `as_of`: the block whose state answers (`httpRequestAt`); `None`: the
/// head's, with what the test wrote since.
fn http_request(
    chain: &mut TestChain,
    sockets: &mut Vec<Option<Rc<HttpSocket>>>,
    packed: &[u8],
    as_of: Option<u32>,
) -> HostResult<i32> {
    let start_time = Instant::now();
    if psio::validate_pssz::<HttpRequest>(packed).is_err() {
        return std_fail("HttpRequest has invalid format");
    }
    let request: HttpRequest = match psio::from_pssz(packed) {
        Ok(request) => request,
        Err(_) => return std_fail("HttpRequest has invalid format"),
    };
    let _scope = chain.scope();

    // EXACTLY that block's state or a refusal: never a later one's.
    let revision = match as_of {
        None => chain.head.clone(),
        Some(num) => match chain.as_of(num) {
            Some(revision) => revision,
            // (-1: the test is told, see `Chain::http_at`)
            None => return Ok(-1),
        },
    };
    let bc = native(BlockContext::new(
        &chain.sys,
        revision,
        chain.writer.clone(),
        true,
    ))?;
    native(bc.start(None, AccountNumber::default(), 0, 0))?;

    let socket = HttpSocket::new(chain.sys.files.borrow().clone());
    *socket.request.borrow_mut() = RequestInfo {
        method: request.method.clone(),
        target: request.target.as_bytes().to_vec(),
        host: request.host.clone(),
    };
    let fd = match sockets.iter().position(|s| s.is_none()) {
        Some(pos) => {
            sockets[pos] = Some(socket.clone());
            pos
        }
        None => {
            if sockets.len() > 0x7fff_ffff {
                return std_fail("Too many open sockets");
            }
            sockets.push(Some(socket.clone()));
            sockets.len() - 1
        }
    };

    {
        let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), DbMode::rpc());
        let start_exec_time = Instant::now();
        let dyn_socket: Rc<dyn Socket> = socket.clone();
        native(
            chain
                .sockets
                .add(&chain.writer, &dyn_socket, Some(&tc.owned_sockets), None),
        )?;
        let action = Action {
            sender: AccountNumber::default(),
            service: "x-http".parse().expect("a valid account name"),
            method: MethodNumber::default(),
            rawData: psio::to_pssz(&(socket.base().id.get(), request)),
        };
        let result = tc.exec_serve(action);
        let mut trace = tc.take_trace();
        if let Err(e) = &result {
            psinode_native::error::fail_trace(&mut trace, &e);
        }
        *socket.trace.borrow_mut() = trace;
        // The run closed the socket with its error's words: answered now
        // that the trace says who failed it
        socket.answer_failure();
        let end_exec_time = Instant::now();
        let billable = tc.get_billable_time();
        socket.query_times.set(Some(QueryTimes {
            pack_time: start_exec_time - start_time,
            service_load_time: (end_exec_time - start_exec_time).saturating_sub(billable),
            // (This node does not measure the time spent in the database
            // apart from the rest.)
            database_time: std::time::Duration::ZERO,
            wasm_exec_time: billable,
            start_time,
        }));
    }

    socket.chain.set(true);
    if !socket.response.borrow().is_empty() {
        socket.log_response(true);
    } else {
        log_serve(&socket, chain);
    }
    Ok(fd as i32)
}

/// `"psibase"`
pub fn link(linker: &mut Linker<State>) -> Result<(), wasmtime::Error> {
    const M: &str = "psibase";

    linker.func_wrap(
        M,
        "abortMessage",
        |mut caller: Caller<'_, State>, ptr: u32, len: u32| -> HostResult<()> {
            let span = check_span(memory_size(&mut caller), ptr, len)?;
            crate::backtrace(&caller);
            let (memory, _) = memory_and_state(&mut caller);
            fail(Fail::Assert(slice(memory, span).to_vec()))
        },
    )?;

    linker.func_wrap(
        M,
        "getResult",
        |mut caller: Caller<'_, State>,
         dest: u32,
         dest_size: u32,
         offset: u32|
         -> HostResult<u32> {
            let span = check_span(memory_size(&mut caller), dest, dest_size)?;
            let (memory, state) = memory_and_state(&mut caller);
            let dest = slice_mut(memory, span);
            let offset = offset as usize;
            if offset < state.result_value.len() && !dest.is_empty() {
                let n = (state.result_value.len() - offset).min(dest.len());
                dest[..n].copy_from_slice(&state.result_value[offset..offset + n]);
            }
            Ok(state.result_value.len() as u32)
        },
    )?;

    linker.func_wrap(
        M,
        "getKey",
        |mut caller: Caller<'_, State>, dest: u32, dest_size: u32| -> HostResult<u32> {
            let span = check_span(memory_size(&mut caller), dest, dest_size)?;
            let (memory, state) = memory_and_state(&mut caller);
            let dest = slice_mut(memory, span);
            let n = state.result_key.len().min(dest.len());
            dest[..n].copy_from_slice(&state.result_key[..n]);
            Ok(state.result_key.len() as u32)
        },
    )?;

    linker.func_wrap(
        M,
        "kvGet",
        |mut caller: Caller<'_, State>,
         chain: u32,
         db: u32,
         key: u32,
         key_len: u32|
         -> HostResult<u32> {
            let span = check_span(memory_size(&mut caller), key, key_len)?;
            let (memory, state) = memory_and_state(&mut caller);
            let key = slice(memory, span).to_vec();
            let chain = chain_of(state, chain)?;
            let access = db_read(db)?;
            let found = with_db(chain, access, |database, id| database.kv_get_raw(id, &key))?;
            Ok(set_value(state, found))
        },
    )?;

    linker.func_wrap(
        M,
        "kvGreaterEqual",
        |mut caller: Caller<'_, State>,
         chain: u32,
         db: u32,
         key: u32,
         key_len: u32,
         match_key_size: u32|
         -> HostResult<u32> {
            let span = check_span(memory_size(&mut caller), key, key_len)?;
            if match_key_size > key_len {
                return std_fail("matchKeySize is larger than key");
            }
            let (memory, state) = memory_and_state(&mut caller);
            let key = slice(memory, span).to_vec();
            let chain = chain_of(state, chain)?;
            let access = db_read(db)?;
            let found = with_db(chain, access, |database, id| {
                database.kv_greater_equal_raw(id, &key, match_key_size as usize)
            })?;
            Ok(set_key_value(state, found))
        },
    )?;

    linker.func_wrap(
        M,
        "kvLessThan",
        |mut caller: Caller<'_, State>,
         chain: u32,
         db: u32,
         key: u32,
         key_len: u32,
         match_key_size: u32|
         -> HostResult<u32> {
            let span = check_span(memory_size(&mut caller), key, key_len)?;
            if match_key_size > key_len {
                return std_fail("matchKeySize is larger than key");
            }
            let (memory, state) = memory_and_state(&mut caller);
            let key = slice(memory, span).to_vec();
            let chain = chain_of(state, chain)?;
            let access = db_read(db)?;
            let found = with_db(chain, access, |database, id| {
                database.kv_less_than_raw(id, &key, match_key_size as usize)
            })?;
            Ok(set_key_value(state, found))
        },
    )?;

    linker.func_wrap(
        M,
        "kvMax",
        |mut caller: Caller<'_, State>,
         chain: u32,
         db: u32,
         key: u32,
         key_len: u32|
         -> HostResult<u32> {
            let span = check_span(memory_size(&mut caller), key, key_len)?;
            let (memory, state) = memory_and_state(&mut caller);
            let key = slice(memory, span).to_vec();
            let chain = chain_of(state, chain)?;
            let access = db_read(db)?;
            let found = with_db(chain, access, |database, id| database.kv_max_raw(id, &key))?;
            Ok(set_key_value(state, found))
        },
    )?;

    linker.func_wrap(
        M,
        "kvPut",
        |mut caller: Caller<'_, State>,
         chain: u32,
         db: u32,
         key: u32,
         key_len: u32,
         value: u32,
         value_len: u32|
         -> HostResult<()> {
            let size = memory_size(&mut caller);
            let key = check_span(size, key, key_len)?;
            let value = check_span(size, value, value_len)?;
            let (memory, state) = memory_and_state(&mut caller);
            let key = slice(memory, key).to_vec();
            let value = slice(memory, value).to_vec();
            state.result_key.clear();
            state.result_value.clear();
            let chain = chain_of(state, chain)?;
            let access = db_write(chain, db)?;
            with_db(chain, access, |database, id| {
                database.kv_put_raw(id, &key, &value)
            })
        },
    )?;

    linker.func_wrap(
        M,
        "kvRemove",
        |mut caller: Caller<'_, State>,
         chain: u32,
         db: u32,
         key: u32,
         key_len: u32|
         -> HostResult<()> {
            let span = check_span(memory_size(&mut caller), key, key_len)?;
            let (memory, state) = memory_and_state(&mut caller);
            let key = slice(memory, span).to_vec();
            state.result_key.clear();
            state.result_value.clear();
            let chain = chain_of(state, chain)?;
            let access = db_write(chain, db)?;
            with_db(chain, access, |database, id| {
                database.kv_remove_raw(id, &key)
            })
        },
    )?;

    // The `events` databases of index threads 1 to 3 (17, 18, 19), for a
    // state that is not made by running its blocks (the loader of a
    // snapshot file): `kvPut` and `kvRemove` refuse them, since on a
    // chain only an index service writes them.
    //
    // clearEvents: leaves all three without a row.
    linker.func_wrap(
        M,
        "clearEvents",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<()> {
            let state = caller.data_mut();
            state.result_key.clear();
            state.result_value.clear();
            let chain = chain_of(state, chain)?;
            if chain.block_context.is_some() {
                return std_fail(WRITE_WHILE_BUILDING);
            }
            for db in psinode_native::fork_db::SNAPSHOT_EVENTS_DBS {
                with_db(chain, Access::Plain(db), |database, id| {
                    while let Some(row) = database.kv_greater_equal_raw(id, &[], 0)? {
                        database.kv_remove_raw(id, &row.key)?;
                    }
                    Ok(())
                })?;
            }
            Ok(())
        },
    )?;

    // putEventsRow: writes one row of one of the three.
    linker.func_wrap(
        M,
        "putEventsRow",
        |mut caller: Caller<'_, State>,
         chain: u32,
         db: u32,
         key: u32,
         key_len: u32,
         value: u32,
         value_len: u32|
         -> HostResult<()> {
            let size = memory_size(&mut caller);
            let key = check_span(size, key, key_len)?;
            let value = check_span(size, value, value_len)?;
            let (memory, state) = memory_and_state(&mut caller);
            let key = slice(memory, key).to_vec();
            let value = slice(memory, value).to_vec();
            state.result_key.clear();
            state.result_value.clear();
            let chain = chain_of(state, chain)?;
            if chain.block_context.is_some() {
                return std_fail(WRITE_WHILE_BUILDING);
            }
            let Some(id @ (DbId::Events1 | DbId::Events2 | DbId::Events3)) = DbId::from_u32(db)
            else {
                return std_fail("not the events database of an index thread");
            };
            with_db(chain, Access::Plain(id), |database, id| {
                database.kv_put_raw(id, &key, &value)
            })
        },
    )?;

    linker.func_wrap(
        M,
        "kvGetStorageUsage",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<u32> {
            let state = caller.data_mut();
            let tc = native(chain_of(state, chain)?.native())?;
            let packed = psio::to_pssz(&tc.storage_usage.get());
            state.result_key.clear();
            state.result_value = packed;
            Ok(state.result_value.len() as u32)
        },
    )?;

    linker.func_wrap(
        M,
        "createChain",
        |mut caller: Caller<'_, State>,
         hot_bytes: u64,
         warm_bytes: u64,
         cool_bytes: u64,
         cold_bytes: u64|
         -> HostResult<u32> {
            let state = caller.data_mut();
            let config = DatabaseConfig {
                hot_bytes,
                warm_bytes,
                cool_bytes,
                cold_bytes,
                ..DatabaseConfig::with_sizes(0)
            };
            let chain = native(TestChain::open(
                &state.shared,
                &std::env::temp_dir(),
                &config,
                OpenMode::Temporary,
            ))?;
            Ok(add_chain(state, chain))
        },
    )?;

    linker.func_wrap(
        M,
        "openChain",
        |mut caller: Caller<'_, State>,
         path: u32,
         path_len: u32,
         oflags: u32,
         fs_rights_base: u64,
         config: u32|
         -> HostResult<u32> {
            let size = memory_size(&mut caller);
            let path = check_span(size, path, path_len)?;
            check_pointer(size, config, 32)?;
            let (memory, state) = memory_and_state(&mut caller);
            let read = fs_rights_base & RIGHTS_FD_READ != 0;
            let write = fs_rights_base & RIGHTS_FD_WRITE != 0;
            let create = oflags & OFLAGS_CREAT != 0;
            let excl = oflags & OFLAGS_EXCL != 0;
            let trunc = oflags & OFLAGS_TRUNC != 0;
            if !read {
                return std_fail("Chain cannot be opened without read access");
            }
            const UNSUPPORTED: &str = "Unsupported combination of flags for openChain";
            let mode = if !write {
                if create || excl || trunc {
                    return std_fail(UNSUPPORTED);
                }
                OpenMode::ReadOnly
            } else {
                match (create, excl, trunc) {
                    (false, false, false) => OpenMode::ReadWrite,
                    (true, false, false) => OpenMode::Create,
                    (true, true, false) => OpenMode::CreateNew,
                    (true, false, true) => OpenMode::Trunc,
                    _ => return std_fail(UNSUPPORTED),
                }
            };
            // The tester ABI: four sizing hints, as laid out by the guest.
            let hint = |index: usize| {
                let at = config as usize + index * 8;
                u64::from_le_bytes(memory[at..at + 8].try_into().expect("8 bytes"))
            };
            let config = if create {
                DatabaseConfig {
                    hot_bytes: hint(0),
                    warm_bytes: hint(1),
                    cool_bytes: hint(2),
                    cold_bytes: hint(3),
                    ..DatabaseConfig::with_sizes(0)
                }
            } else {
                DatabaseConfig::with_sizes(1 << 27)
            };
            let path = String::from_utf8_lossy(slice(memory, path)).into_owned();
            let chain = native(TestChain::open(
                &state.shared,
                std::path::Path::new(&path),
                &config,
                mode,
            ))?;
            Ok(add_chain(state, chain))
        },
    )?;

    // Called before a chain is opened at `path`: if the program does not
    // end with success, what it made at the path is removed once the
    // chains are closed (main.rs). Noted here: whether there is anything
    // at the path, and the names in it.
    linker.func_wrap(
        M,
        "removeOnFailure",
        |mut caller: Caller<'_, State>, path: u32, path_len: u32| -> HostResult<()> {
            let span = check_span(memory_size(&mut caller), path, path_len)?;
            let (memory, state) = memory_and_state(&mut caller);
            let path = String::from_utf8_lossy(slice(memory, span)).into_owned();
            let path = std::path::PathBuf::from(path);
            // (Kept as an absolute path: the program may change nothing
            // about where it runs, but what is removed is what was asked.)
            let path = std::path::absolute(&path).unwrap_or(path);
            let found = std::fs::symlink_metadata(&path)
                .is_ok()
                .then(|| crate::state::entries_of(&path));
            state.remove_on_failure.push((path, found));
            Ok(())
        },
    )?;

    linker.func_wrap(
        M,
        "cloneChain",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<u32> {
            let state = caller.data_mut();
            let shared = state.shared.clone();
            let clone = native(TestChain::clone_of(&shared, chain_of(state, chain)?))?;
            Ok(add_chain(state, clone))
        },
    )?;

    linker.func_wrap(
        M,
        "getFork",
        |mut caller: Caller<'_, State>, chain: u32, id: u32| -> HostResult<()> {
            check_pointer(memory_size(&mut caller), id, 32)?;
            let (memory, state) = memory_and_state(&mut caller);
            let id: Checksum256 = memory[id as usize..id as usize + 32]
                .try_into()
                .expect("32 bytes");
            if !native(chain_of(state, chain)?.set_fork(&id))? {
                return std_fail(format!(
                    "Cannot find state for block {}",
                    psinode_config::log::hash_to_string(&id)
                ));
            }
            Ok(())
        },
    )?;

    linker.func_wrap(
        M,
        "destroyChain",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<()> {
            let state = caller.data_mut();
            chain_of(state, chain)?;
            state.chains[chain as usize] = None;
            while matches!(state.chains.last(), Some(None)) {
                state.chains.pop();
            }
            Ok(())
        },
    )?;

    linker.func_wrap(
        M,
        "startBlock",
        |mut caller: Caller<'_, State>,
         chain: u32,
         time_seconds: u32,
         producer: u64,
         term: u32,
         commit_num: u32|
         -> HostResult<()> {
            let state = caller.data_mut();
            native(chain_of(state, chain)?.start_block(
                Some(BlockTime::from_ticks(time_seconds)),
                AccountNumber::new(producer),
                term,
                commit_num,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "finishBlock",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<()> {
            let state = caller.data_mut();
            native(chain_of(state, chain)?.finish_block())
        },
    )?;

    // A block given as its stored row (a block log's row): run on the
    // chain's head and made the head. The row is refused unless it is
    // exactly a stored block and the block is the head's next; then the
    // test process ends, as for any call a chain cannot do. The block's
    // id (32 bytes) is left for getResult; returns 32.
    linker.func_wrap(
        M,
        "pushStoredBlock",
        |mut caller: Caller<'_, State>, chain: u32, row: u32, row_len: u32| -> HostResult<u32> {
            let span = check_span(memory_size(&mut caller), row, row_len)?;
            let (memory, state) = memory_and_state(&mut caller);
            let row = slice(memory, span).to_vec();
            let id = native(chain_of(state, chain)?.push_stored_block(&row))?;
            state.result_key.clear();
            state.result_value = id.to_vec();
            Ok(state.result_value.len() as u32)
        },
    )?;

    // The events of the blocks finished since the last call, in the order
    // emitted: a packed list of EmittedEvent, for getResult.
    linker.func_wrap(
        M,
        "takeEvents",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<u32> {
            let state = caller.data_mut();
            let events = std::mem::take(&mut chain_of(state, chain)?.emitted_events);
            state.result_key.clear();
            state.result_value = psio::to_pssz(&events);
            Ok(state.result_value.len() as u32)
        },
    )?;

    // Whether a limit that a service arms for a run of the chain
    // (`setMaxCpuTime`) ends the run: 0 no, which a chain starts with,
    // anything else yes (`TestChain::set_cut_runs`).
    linker.func_wrap(
        M,
        "testerCutRuns",
        |mut caller: Caller<'_, State>, chain: u32, on: u32| -> HostResult<()> {
            let state = caller.data_mut();
            chain_of(state, chain)?.set_cut_runs(on != 0);
            Ok(())
        },
    )?;

    // The chain's vault: 1 makes and unlocks it with the test secret, 2
    // locks it (`TestChain::set_vault`).
    linker.func_wrap(
        M,
        "testerVault",
        |mut caller: Caller<'_, State>, chain: u32, mode: u32| -> HostResult<()> {
            let state = caller.data_mut();
            native(chain_of(state, chain)?.set_vault(mode))
        },
    )?;

    // The size a code's stream inflates to, by the one decoder and within
    // the limit for a module, for a tester program that forms a code row
    // and links no decoder: the snapshot tools, from the code a header
    // carried (doc/consensus/claims.md, "Headers"). -1 for bytes that are
    // not code; the result buffer then holds the rule's text. No chain is
    // named and nothing is written.
    linker.func_wrap(
        M,
        "testerCodeInflatedSize",
        |mut caller: Caller<'_, State>, code: u32, code_len: u32| -> HostResult<i64> {
            let span = check_span(memory_size(&mut caller), code, code_len)?;
            let (memory, state) = memory_and_state(&mut caller);
            let answer =
                psibase::inflated_size(slice(memory, span), u64::from(psibase::MAX_INFLATED_CODE));
            state.result_key.clear();
            Ok(match answer {
                Ok(size) => {
                    state.result_value.clear();
                    size as i64
                }
                Err(why) => {
                    state.result_value = why.text().as_bytes().to_vec();
                    -1
                }
            })
        },
    )?;

    // A typed secret of the chain's vault (`TestChain::set_vault_secret`).
    linker.func_wrap(
        M,
        "testerVaultSecret",
        |mut caller: Caller<'_, State>,
         chain: u32,
         label: u32,
         label_len: u32,
         value: u32,
         value_len: u32|
         -> HostResult<()> {
            let size = memory_size(&mut caller);
            let label = check_span(size, label, label_len)?;
            let value = check_span(size, value, value_len)?;
            let (memory, state) = memory_and_state(&mut caller);
            let label = String::from_utf8_lossy(slice(memory, label)).into_owned();
            let value = slice(memory, value).to_vec();
            native(chain_of(state, chain)?.set_vault_secret(&label, &value))
        },
    )?;

    linker.func_wrap(
        M,
        "checkoutSubjective",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<()> {
            let state = caller.data_mut();
            let tc = native(chain_of(state, chain)?.native())?;
            native(tc.block_context.db.checkout_subjective())
        },
    )?;

    linker.func_wrap(
        M,
        "commitSubjective",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<u32> {
            let state = caller.data_mut();
            let chain = chain_of(state, chain)?;
            let tc = native(chain.native())?;
            let committed = native(
                tc.block_context
                    .db
                    .commit_subjective_sockets(&chain.sockets, &tc.owned_sockets),
            )?;
            Ok(u32::from(committed))
        },
    )?;

    linker.func_wrap(
        M,
        "abortSubjective",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<()> {
            let state = caller.data_mut();
            let tc = native(chain_of(state, chain)?.native())?;
            native(tc.block_context.db.abort_subjective())
        },
    )?;

    linker.func_wrap(
        M,
        "commitState",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<()> {
            let state = caller.data_mut();
            native(chain_of(state, chain)?.write_revision())
        },
    )?;

    // State deltas (doc/consensus/state-deltas.md, sections 6 and 6a):
    // what names the state delta of the block `id` (32 bytes), from the
    // block's entry in the chain's fork database: the packed
    // StateDeltaRef, 40 bytes (the id, the size as a u64), for getResult;
    // returns its size. 0xffffffff, and nothing for getResult, if the
    // entry names none.
    linker.func_wrap(
        M,
        "getDeltaRef",
        |mut caller: Caller<'_, State>, chain: u32, id: u32| -> HostResult<u32> {
            let span = check_span(memory_size(&mut caller), id, 32)?;
            let (memory, state) = memory_and_state(&mut caller);
            let id: Checksum256 = slice(memory, span).try_into().expect("32 bytes");
            let reference = native(chain_of(state, chain)?.delta_reference(&id))?;
            state.result_key.clear();
            match reference {
                Some(reference) => {
                    state.result_value = psio::to_pssz(&reference);
                    Ok(state.result_value.len() as u32)
                }
                None => {
                    state.result_value.clear();
                    Ok(u32::MAX)
                }
            }
        },
    )?;

    // commitState, and the packed StateDeltaRef at `reference` (exactly
    // 40 bytes) is written to the head's entry as what names the head's
    // state delta, in the same publication.
    linker.func_wrap(
        M,
        "commitStateWithDelta",
        |mut caller: Caller<'_, State>, chain: u32, reference: u32, len: u32| -> HostResult<()> {
            let span = check_span(memory_size(&mut caller), reference, len)?;
            let (memory, state) = memory_and_state(&mut caller);
            let bytes = slice(memory, span);
            if bytes.len() != 40 {
                return std_fail("commitStateWithDelta: a state delta reference is 40 bytes");
            }
            let reference = psibase::StateDeltaRef {
                id: bytes[..32].try_into().expect("32 bytes"),
                size: u64::from_le_bytes(bytes[32..].try_into().expect("8 bytes")),
            };
            native(chain_of(state, chain)?.write_revision_with_delta(&reference))
        },
    )?;

    linker.func_wrap(
        M,
        "runAction",
        |mut caller: Caller<'_, State>,
         chain: u32,
         mode: u32,
         head: u32,
         args: u32,
         args_len: u32|
         -> HostResult<u32> {
            let span = check_span(memory_size(&mut caller), args, args_len)?;
            let (memory, state) = memory_and_state(&mut caller);
            let chain = chain_of(state, chain)?;
            let action: Action = native(psio::from_pssz(slice(memory, span)))?;
            // (A C++ bool parameter: any non-zero i32 is true.)
            let trace = run_action(chain, mode, head != 0, action)?;
            set_trace(state, &trace)
        },
    )?;

    linker.func_wrap(
        M,
        "pushTransaction",
        |mut caller: Caller<'_, State>, chain: u32, args: u32, args_len: u32| -> HostResult<u32> {
            let span = check_span(memory_size(&mut caller), args, args_len)?;
            let (memory, state) = memory_and_state(&mut caller);
            let timing = state.timing;
            let chain = chain_of(state, chain)?;
            let signed: SignedTransaction = native(psio::from_pssz(slice(memory, span)))?;
            let trace = push_transaction(chain, signed, timing)?;
            set_trace(state, &trace)
        },
    )?;

    linker.func_wrap(
        M,
        "httpRequest",
        |mut caller: Caller<'_, State>, chain: u32, args: u32, args_len: u32| -> HostResult<i32> {
            let span = check_span(memory_size(&mut caller), args, args_len)?;
            let (memory, state) = memory_and_state(&mut caller);
            let packed = slice(memory, span).to_vec();
            let State {
                chains, sockets, ..
            } = state;
            let chain = match chains.get_mut(chain as usize) {
                Some(Some(chain)) => chain,
                _ => return std_fail("chain does not exist or was destroyed"),
            };
            http_request(chain, sockets, &packed, None)
        },
    )?;

    // A request answered from the state as of a block the chain finished
    // or applied, exactly: for one that is not kept, -1 and no socket.
    linker.func_wrap(
        M,
        "httpRequestAt",
        |mut caller: Caller<'_, State>,
         chain: u32,
         block_num: u32,
         args: u32,
         args_len: u32|
         -> HostResult<i32> {
            let span = check_span(memory_size(&mut caller), args, args_len)?;
            let (memory, state) = memory_and_state(&mut caller);
            let packed = slice(memory, span).to_vec();
            let State {
                chains, sockets, ..
            } = state;
            let chain = match chains.get_mut(chain as usize) {
                Some(Some(chain)) => chain,
                _ => return std_fail("chain does not exist or was destroyed"),
            };
            http_request(chain, sockets, &packed, Some(block_num))
        },
    )?;

    linker.func_wrap(
        M,
        "socketRecv",
        |mut caller: Caller<'_, State>, fd: i32, nbytes: u32| -> HostResult<u32> {
            check_pointer(memory_size(&mut caller), nbytes, 4)?;
            let (memory, state) = memory_and_state(&mut caller);
            let Some(socket) = usize::try_from(fd)
                .ok()
                .and_then(|fd| state.sockets.get(fd))
                .and_then(|s| s.clone())
            else {
                return Ok(ERRNO_BADF);
            };
            if socket.response.borrow().is_empty() {
                return Ok(ERRNO_AGAIN);
            }
            state.result_value = std::mem::take(&mut *socket.response.borrow_mut());
            state.result_key.clear();
            put_u32(memory, nbytes, state.result_value.len() as u32);

            let base = socket.base();
            if !base.closed.get() {
                return std_fail("Socket is not ready to close");
            }
            if base.notify_close.get() {
                return std_fail("Not implemented: socket close notifications");
            }
            if let Some(parent) = base.sockets() {
                let writer = parent.shared_db.create_writer();
                native(parent.remove_socket(&writer, &*socket))?;
            }
            state.sockets[fd as usize] = None;
            Ok(0)
        },
    )?;

    Ok(())
}
