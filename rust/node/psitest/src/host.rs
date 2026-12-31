//! The tester's host functions (module `psibase`), given to the test
//! module's engine: registered as `register_callbacks` of
//! `programs/psitest/main.cpp` registers them.
//! What each one does is in `psitest-chain` (`host.rs`); here a function
//! is handed the module's memory and the tester's state, and what it
//! fails with is turned into the engine's failure.

use crate::state::{
    check_span, fail, memory_and_state, memory_size, raise, slice, Fail, HostResult, State,
};
use psitest_chain::host as tester;
use wasmtime::{Caller, Linker};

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
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::get_result(
                memory,
                &mut state.tester,
                dest,
                dest_size,
                offset,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "getKey",
        |mut caller: Caller<'_, State>, dest: u32, dest_size: u32| -> HostResult<u32> {
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::get_key(memory, &mut state.tester, dest, dest_size))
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
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::kv_get(
                &*memory,
                &mut state.tester,
                chain,
                db,
                key,
                key_len,
            ))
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
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::kv_greater_equal(
                &*memory,
                &mut state.tester,
                chain,
                db,
                key,
                key_len,
                match_key_size,
            ))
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
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::kv_less_than(
                &*memory,
                &mut state.tester,
                chain,
                db,
                key,
                key_len,
                match_key_size,
            ))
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
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::kv_max(
                &*memory,
                &mut state.tester,
                chain,
                db,
                key,
                key_len,
            ))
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
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::kv_put(
                &*memory,
                &mut state.tester,
                chain,
                db,
                key,
                key_len,
                value,
                value_len,
            ))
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
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::kv_remove(
                &*memory,
                &mut state.tester,
                chain,
                db,
                key,
                key_len,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "clearEvents",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<()> {
            raise(tester::clear_events(&mut caller.data_mut().tester, chain))
        },
    )?;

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
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::put_events_row(
                &*memory,
                &mut state.tester,
                chain,
                db,
                key,
                key_len,
                value,
                value_len,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "kvGetStorageUsage",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<u32> {
            raise(tester::kv_get_storage_usage(
                &mut caller.data_mut().tester,
                chain,
            ))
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
            raise(tester::create_chain(
                &mut caller.data_mut().tester,
                &std::env::temp_dir(),
                hot_bytes,
                warm_bytes,
                cool_bytes,
                cold_bytes,
            ))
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
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::open_chain(
                &*memory,
                &mut state.tester,
                path,
                path_len,
                oflags,
                fs_rights_base,
                config,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "removeOnFailure",
        |mut caller: Caller<'_, State>, path: u32, path_len: u32| -> HostResult<()> {
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::remove_on_failure(
                &*memory,
                &mut state.tester,
                path,
                path_len,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "cloneChain",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<u32> {
            raise(tester::clone_chain(&mut caller.data_mut().tester, chain))
        },
    )?;

    linker.func_wrap(
        M,
        "getFork",
        |mut caller: Caller<'_, State>, chain: u32, id: u32| -> HostResult<()> {
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::get_fork(&*memory, &mut state.tester, chain, id))
        },
    )?;

    linker.func_wrap(
        M,
        "destroyChain",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<()> {
            raise(tester::destroy_chain(&mut caller.data_mut().tester, chain))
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
            raise(tester::start_block(
                &mut caller.data_mut().tester,
                chain,
                time_seconds,
                producer,
                term,
                commit_num,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "finishBlock",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<()> {
            raise(tester::finish_block(&mut caller.data_mut().tester, chain))
        },
    )?;

    linker.func_wrap(
        M,
        "pushStoredBlock",
        |mut caller: Caller<'_, State>, chain: u32, row: u32, row_len: u32| -> HostResult<u32> {
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::push_stored_block(
                &*memory,
                &mut state.tester,
                chain,
                row,
                row_len,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "takeEvents",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<u32> {
            raise(tester::take_events(&mut caller.data_mut().tester, chain))
        },
    )?;

    linker.func_wrap(
        M,
        "testerCutRuns",
        |mut caller: Caller<'_, State>, chain: u32, on: u32| -> HostResult<()> {
            raise(tester::tester_cut_runs(
                &mut caller.data_mut().tester,
                chain,
                on,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "testerVault",
        |mut caller: Caller<'_, State>, chain: u32, mode: u32| -> HostResult<()> {
            raise(tester::tester_vault(
                &mut caller.data_mut().tester,
                chain,
                mode,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "testerCodeInflatedSize",
        |mut caller: Caller<'_, State>, code: u32, code_len: u32| -> HostResult<i64> {
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::tester_code_inflated_size(
                &*memory,
                &mut state.tester,
                code,
                code_len,
            ))
        },
    )?;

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
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::tester_vault_secret(
                &*memory,
                &mut state.tester,
                chain,
                label,
                label_len,
                value,
                value_len,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "checkoutSubjective",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<()> {
            raise(tester::checkout_subjective(
                &mut caller.data_mut().tester,
                chain,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "commitSubjective",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<u32> {
            raise(tester::commit_subjective(
                &mut caller.data_mut().tester,
                chain,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "abortSubjective",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<()> {
            raise(tester::abort_subjective(
                &mut caller.data_mut().tester,
                chain,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "commitState",
        |mut caller: Caller<'_, State>, chain: u32| -> HostResult<()> {
            raise(tester::commit_state(&mut caller.data_mut().tester, chain))
        },
    )?;

    linker.func_wrap(
        M,
        "getDeltaRef",
        |mut caller: Caller<'_, State>, chain: u32, id: u32| -> HostResult<u32> {
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::get_delta_ref(
                &*memory,
                &mut state.tester,
                chain,
                id,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "commitStateWithDelta",
        |mut caller: Caller<'_, State>, chain: u32, reference: u32, len: u32| -> HostResult<()> {
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::commit_state_with_delta(
                &*memory,
                &mut state.tester,
                chain,
                reference,
                len,
            ))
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
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::run_action(
                &*memory,
                &mut state.tester,
                chain,
                mode,
                head,
                args,
                args_len,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "pushTransaction",
        |mut caller: Caller<'_, State>, chain: u32, args: u32, args_len: u32| -> HostResult<u32> {
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::push_transaction(
                &*memory,
                &mut state.tester,
                chain,
                args,
                args_len,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "httpRequest",
        |mut caller: Caller<'_, State>, chain: u32, args: u32, args_len: u32| -> HostResult<i32> {
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::http_request(
                &*memory,
                &mut state.tester,
                chain,
                args,
                args_len,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "httpRequestAt",
        |mut caller: Caller<'_, State>,
         chain: u32,
         block_num: u32,
         args: u32,
         args_len: u32|
         -> HostResult<i32> {
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::http_request_at(
                &*memory,
                &mut state.tester,
                chain,
                block_num,
                args,
                args_len,
            ))
        },
    )?;

    linker.func_wrap(
        M,
        "socketRecv",
        |mut caller: Caller<'_, State>, fd: i32, nbytes: u32| -> HostResult<u32> {
            let (memory, state) = memory_and_state(&mut caller);
            raise(tester::socket_recv(memory, &mut state.tester, fd, nbytes))
        },
    )?;

    Ok(())
}
