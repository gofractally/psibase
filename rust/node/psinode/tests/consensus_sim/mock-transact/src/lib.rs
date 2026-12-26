//! A bare `transact`, for the tests of the consensus algorithm: a
//! transaction's actions are taken as what they ask of the node's own
//! tables, with no check of who sent them.
//!
//! - `producers::setConsensus(consensus)`: the status row's next consensus
//!   becomes this one (with the current verify services and wasm
//!   configuration), pending from the current block.
//! - `transact::setVerify(service, code)`: `service` becomes a verify
//!   service with this code.
//! - The start of a block is passed over. Built with the feature `marked`
//!   (`MockTransactMarked.wasm`), it emits one UI event that names
//!   `alice` and carries the notify mark, so that every block has a
//!   marked event (gofractally/psibase#2856).
#![allow(non_snake_case)]

use psibase::native::{abort_message, kv_get, kv_put, KvHandle};
use psibase::native_raw::KvMode;
use psibase::{
    AccountNumber, CodeByHashRow, CodeRow, Consensus, ConsensusData, DbId, MethodNumber,
    PendingConsensus, ProcessTransactionArgs, StatusRow, Transaction, TRANSACTION_SERVICE,
};

fn check(condition: bool, message: &str) {
    if !condition {
        abort_message(message);
    }
}

fn native() -> KvHandle {
    KvHandle::open_direct(DbId::Native, &[], KvMode::ReadWrite)
}

fn set_consensus(data: ConsensusData) {
    let native = native();
    let status: Option<StatusRow> = kv_get(&native, &psibase::status_key()).unwrap_or(None);
    let Some(mut status) = status else {
        abort_message("Missing status row")
    };
    check(
        status
            .consensus
            .next
            .as_ref()
            .is_none_or(|next| next.blockNum == status.current.blockNum),
        "Consensus update pending",
    );
    let current = &status.consensus.current;
    status.consensus.next = Some(PendingConsensus {
        consensus: Consensus {
            data,
            services: current.services.clone(),
            wasmConfig: current.wasmConfig.clone(),
            aggregateFinality: current.aggregateFinality,
        },
        blockNum: status.current.blockNum,
    });
    kv_put(&native, &status.key(), &status);
}

fn set_verify(service: AccountNumber, code: Vec<u8>) {
    let native = native();
    // A service puts a module in a stream WITHOUT compressing it
    // (doc/consensus/claims.md, section 5): no compressor is part of a
    // service, and the bytes, and so the hash, are the ones the C++ mock
    // gives for the same module.
    let size = u32::try_from(code.len()).expect("a module is under 4 GiB");
    let by_hash = CodeByHashRow::of_code(psibase::code_not_compressed(&code), size, 0, 0);
    let codeHash = by_hash.codeHash.clone();
    kv_put(&native, &by_hash.key(), &by_hash);
    let row = CodeRow {
        codeNum: service,
        flags: CodeRow::IS_VERIFY,
        codeHash,
        vmType: 0,
        vmVersion: 0,
    };
    kv_put(&native, &row.key(), &row);
}

/// # Safety
/// The node's call: `args_len` bytes at `args`, placed through
/// `psibase_alloc`.
#[no_mangle]
pub unsafe extern "C" fn processTransaction(args: *mut u8, args_len: u32) {
    let packed = Vec::from_raw_parts(args, args_len as usize, args_len as usize);
    let Ok(args) = psio::from_pssz::<ProcessTransactionArgs>(&packed) else {
        abort_message("invalid arguments of processTransaction")
    };
    let Ok(transaction) = psio::from_pssz::<Transaction>(args.transaction.bytes()) else {
        abort_message("invalid arguments of processTransaction")
    };
    let producers: AccountNumber = psibase::account!("producers");
    for action in transaction.actions {
        if action.sender == AccountNumber::default()
            && action.service == TRANSACTION_SERVICE
            && action.method == MethodNumber::from("startBlock")
        {
            #[cfg(feature = "marked")]
            psibase::emit_ui_event_notify(1, &[psibase::account!("alice")], b"block", 0);
            continue;
        }
        if action.service == TRANSACTION_SERVICE && action.method == MethodNumber::from("setVerify")
        {
            let Ok((service, code)) = psio::from_pssz::<(AccountNumber, Vec<u8>)>(&action.rawData)
            else {
                abort_message("invalid arguments of setVerify")
            };
            set_verify(service, code);
            continue;
        }
        check(action.service == producers, "wrong service");
        check(
            action.method == MethodNumber::from("setConsensus"),
            "wrong method",
        );
        let Ok((consensus,)) = psio::from_pssz::<(ConsensusData,)>(&action.rawData) else {
            abort_message("invalid arguments of setConsensus")
        };
        set_consensus(consensus);
    }
}

/// An action sent to it does nothing.
///
/// # Safety
/// The node's call.
#[no_mangle]
pub unsafe extern "C" fn called(
    _sender: u64,
    _service: u64,
    _method: u64,
    _args: *mut u8,
    _args_len: u32,
) {
}

// What the standard library asks of WASI, answered here so that the module
// imports host functions only (the C library calls these names, and they
// are imports unless the module defines them): there is no environment,
// nothing is written, and an exit is a trap.
mod wasi {
    #[no_mangle]
    unsafe extern "C" fn __imported_wasi_snapshot_preview1_environ_sizes_get(
        count: *mut usize,
        size: *mut usize,
    ) -> i32 {
        *count = 0;
        *size = 0;
        0
    }
    #[no_mangle]
    extern "C" fn __imported_wasi_snapshot_preview1_environ_get(
        _environ: *mut *mut u8,
        _buf: *mut u8,
    ) -> i32 {
        0
    }
    #[repr(C)]
    struct Ciovec {
        buf: *const u8,
        len: usize,
    }
    #[no_mangle]
    unsafe extern "C" fn __imported_wasi_snapshot_preview1_fd_write(
        _fd: i32,
        iovs: *const Ciovec,
        iovs_len: usize,
        written: *mut usize,
    ) -> i32 {
        let mut total = 0;
        for i in 0..iovs_len {
            total += (*iovs.add(i)).len;
        }
        *written = total;
        0
    }
    #[no_mangle]
    extern "C" fn __imported_wasi_snapshot_preview1_proc_exit(_code: i32) -> ! {
        core::arch::wasm32::unreachable()
    }
}
