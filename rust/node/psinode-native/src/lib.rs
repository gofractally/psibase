//! The native side of psinode: the Rust port of `libraries/psibase/native`.
//!
//! One module for each C++ file, with the C++ names:
//!
//! | Module | C++ |
//! |---|---|
//! | [`db`] | `db.hpp`, `usePsitri.cpp`: the database layer |
//! | [`db_mode`] | `DbMode` and the per-database rules of `kvOpen` and `kvPut` |
//! | [`bucket_set`] | `BucketSet.{hpp,cpp}`: a service's database handles |
//! | [`native_functions`] | `NativeFunctions.{hpp,cpp}`: the host functions |
//! | [`execution_context`] | `ExecutionContext.hpp`, `ExecutionContextWasmtime.cpp`: one service in one transaction |
//! | [`action_context`] | `ActionContext.hpp` |
//! | [`transaction_context`] | `TransactionContext.{hpp,cpp}` |
//! | [`block_context`] | `BlockContext.{hpp,cpp}` |
//! | [`system_context`] | `SystemContext.{hpp,cpp}` |
//! | [`vm_engine`] | `VmEngine.{hpp,cpp}`: `setCode`, the module cache |
//! | [`prover`], [`verify_prover`] | `Prover.hpp`, `VerifyProver.{hpp,cpp}` |
//! | [`header_validation`] | common `headerValidation.hpp` |
//! | [`fork_db`] | the validation side of `ForkDb.hpp`: header state, signatures, `execute_block` |
//! | [`error`] | the exception types the C++ tells apart |
//! | [`socket`] | `Socket.{hpp,cpp}`: sockets as native objects |
//! | [`log_socket`] | `LogSocket.{hpp,cpp}`: socket 1, the node's log |
//! | [`mount`] | `Mount.{hpp,cpp}`: the host files `readFile` reads (`psinode/MOUNTS.md`) |
//! | [`watchdog`] | `Watchdog.{hpp,cpp}`: time limits |
//! | [`published`] | not in the C++: a value one thread publishes and many read without a lock (the head) |
//! | [`usage`] | usage metering: identities, counters, retention (`usage.hpp`, `usage.cpp`) |
//! | [`usage_meter`] | `UsageMeter.{hpp,cpp}`: the node's usage meter, a connection's identity, and who may write a `SocketIdentityRow` or a `RunOriginRow` |
//! | [`run_queue`] | `RunQueue.{hpp,cpp}`, `BlockContext::callRun` / `callTimer` / `execAsync*` |
//!
//! The storage adapter under [`db`] is the crate `psinode-storage`; the wasm
//! engine under [`execution_context`] is `psizam::engine`. `NOTES.md` has the
//! transaction and block flow, every native function with its C++ source,
//! and what is not ported.

pub mod action_context;
pub mod block_compressor;
pub mod block_context;
pub mod block_store_stats;
pub mod boot_watch;
pub mod bucket_set;
pub mod budget;
pub mod claim_memory;
pub mod clock;
pub mod db;
pub mod db_mode;
pub mod delta_attest;
pub mod deployments;
pub mod error;
pub mod event_indexer;
pub mod execution_context;
pub mod file_store;
pub mod fork_db;
pub mod header_validation;
pub mod health;
pub mod index_gas;
pub mod index_threads;
pub mod log_socket;
pub mod mount;
pub mod native_functions;
pub mod prover;
pub mod published;
pub mod run_queue;
pub mod section_stats;
pub mod socket;
pub mod state_delta;
pub mod state_delta_merge;
pub mod state_delta_merger;
pub mod state_delta_prune;
pub mod state_delta_set;
pub mod state_deltas;
pub mod state_tree;
pub mod system_context;
pub mod transaction_context;
pub mod ui_event_stream;
pub mod ui_events;
pub mod usage;
pub mod usage_meter;
pub mod verify_prover;
pub mod vm_engine;
pub mod watchdog;

pub use error::{Error, Result};

/// SHA-256 as the node computes it (`psibase::sha256`, the hash of block ids,
/// merkle nodes and signed digests): the answers are fixed, and the speed is
/// the processor's SHA instructions where it has them (Cargo.toml, `sha2`).
#[cfg(test)]
mod sha256_tests {
    fn hex(data: &[u8]) -> String {
        data.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn pattern(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i * 31 + (i >> 8) * 7) as u8).collect()
    }

    /// FIPS 180-4 answers, and inputs around the block and padding edges (the
    /// last two digests are what the portable code gave before the feature).
    #[test]
    fn known_answers() {
        let cases: [(&[u8], &str); 3] = [
            (
                b"",
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
            (
                b"abc",
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            (
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
                "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
            ),
        ];
        for (input, expected) in cases {
            assert_eq!(hex(&psibase::sha256(input)[..]), expected);
        }
        let million_a = vec![b'a'; 1_000_000];
        assert_eq!(
            hex(&psibase::sha256(&million_a)[..]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
        // One digest over the digests of every length from 0 to 300 bytes:
        // each position of the padding in a block, and several blocks.
        let mut all = Vec::new();
        for len in 0..=300 {
            all.extend_from_slice(&psibase::sha256(&pattern(len))[..]);
        }
        assert_eq!(
            hex(&psibase::sha256(&all)[..]),
            "3ce773973a475c54363cfa63a018f93f9e497aa7d00f5e20a233b79d4b3a1507"
        );
        assert_eq!(
            hex(&psibase::sha256(&pattern(1 << 20))[..]),
            "e98c46781adca31c1f87ee1bcf87ffb51b868a43ad473cbc1a12486caf9b7ed9"
        );
    }

    /// `cargo test -r -p psinode-native --lib sha256_tests::speed -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement: prints ns per byte over 1 MiB"]
    fn speed() {
        let data = pattern(1 << 20);
        let mut best = f64::MAX;
        for _ in 0..50 {
            let start = std::time::Instant::now();
            std::hint::black_box(psibase::sha256(std::hint::black_box(&data)));
            best = best.min(start.elapsed().as_nanos() as f64 / data.len() as f64);
        }
        println!("sha256 over 1 MiB: {best:.3} ns/byte (best of 50)");
    }
}
