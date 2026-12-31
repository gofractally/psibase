//! Index threads (`src/index_threads.rs`, `INDEX-THREADS.md`;
//! gofractally/psibase#2405) on real block contexts: index requests made
//! by a `transact` in every transaction, handled by index services on
//! index threads 1 to 3.
//!
//! * the same blocks, the same record of failed events and the same
//!   `events` databases whether the work is done on threads or on the
//!   chain thread (events.md PB-E15), and on a node that applies the
//!   blocks instead of producing them;
//! * a service on the chain thread reads an `events` database as the block
//!   before left it, never as the block in progress has it;
//! * an event that fails leaves no row of its own and one bit; a node
//!   that follows runs it too and holds the block to the bit;
//! * a block whose record is not valid is refused;
//! * a block that is given up leaves nothing, and two blocks on one parent
//!   each have their own `events` databases;
//! * the header's root is the chain's root service's.

mod common;
use common::index_services::*;
use common::{Map, Scratch};
use psibase::{
    AccountNumber, Action, Block, BlockTime, Checksum256, Claim, CodeRow, DbId, GenesisActionData,
    GenesisService, SignedTransaction, Tapos, Transaction,
};
use psinode_native::block_context::{BlockContext, StatedGas};
use psinode_native::db::{ConstRevisionPtr, Database, SharedDatabase, WriterPtr};
use psinode_native::index_threads::{unpack_record, IndexThreads, Spawn};
use psinode_native::prover::FixedProver;
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_native::watchdog::WatchdogManager;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::rc::Rc;
use std::sync::Arc;

/// The account whose number is `more` above that of `name`: it shares the
/// first 7 bytes of its key (what the tests' services have no name for).
fn beside(name: &str, more: u64) -> AccountNumber {
    AccountNumber::new(account(name).value + more)
}

/// The rows of an `events` database as the one index service that wrote
/// them names them: without the account they are under. (The table of
/// failed events, which is the node's, keeps its keys.) Rows of two
/// services with one name are a mistake of the test.
fn scoped(rows: &Map) -> Map {
    let failed = psio::to_key(&psibase::failed_index_event_prefix());
    let mut out = Map::new();
    for (key, value) in rows {
        let key = if key.starts_with(&failed) {
            key.clone()
        } else {
            key[8..].to_vec()
        };
        assert!(
            out.insert(key, value.clone()).is_none(),
            "two services' rows under one name"
        );
    }
    out
}

/// The rows of one index service in an `events` database, as it names them.
fn rows_of(rows: &Map, service: &str) -> Map {
    let prefix = psio::to_key(&account(service));
    rows.iter()
        .filter(|(key, _)| key.starts_with(&prefix))
        .map(|(key, value)| (key[8..].to_vec(), value.clone()))
        .collect()
}

/// What a transaction asks of the index services.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Load {
    /// Four requests: `idxa` on thread 3, `idxb` on thread 2 (its value is
    /// what the transaction read in `events3`), `idxfail` on thread 3,
    /// `idxroot`, which cannot fail, on thread 1.
    Standard,
    /// The standard four and one to `idxslow`, which never ends, on
    /// thread 2 with 20 ms of gas.
    WithSlow,
    /// A request to `idxa` alone.
    One,
    /// The standard four, with an `idxfail` that fails by `abortMessage`
    /// and not by a trap.
    Aborts,
    /// The standard four, with an `idxfail` that does not fail.
    Returns,
    /// A request to `idxslow` alone, with 1,000,000 of gas.
    Slow,
    /// A request to this service on thread 3, which makes a call:
    /// `idxcall` calls another index service, `idxopens` calls `db::open`
    /// for its own rows.
    Calls(&'static str),
    /// A request to `idxfail` alone, with a value of this many bytes.
    Fails(u32),
    /// A request to `idxbench` on thread 3, which does case this of
    /// [`BENCH`] over and over.
    Bench(usize),
    /// A request to `idxroot` on thread 1; a transaction with an action
    /// also makes one to `idxslow` on thread 2 with 20,000,000 gas.
    SlowIfAction,
    /// The standard four, and then one to `idxb` whose value is what
    /// `indexGasStated` says (8 bytes).
    Billed,
    /// A request to `idxroot` on thread 1 with a value of this many bytes.
    RootValue(u32),
    /// A request to `idxtree` on thread 1, the chain's root service once
    /// the chain names it. The service's `endBlock` fails when it has
    /// counted this many events (0: never), and first makes this many
    /// turns of a loop.
    Tree(u32, u32),
    /// A request to `idxtree` on thread 1, here a root service whose
    /// event fails, after it has stored and reported, when it is this
    /// many-th event of its instance ([`rooting`]).
    Rooting(u32),
    /// A request to each of `idxown` and `idxnum` on thread 3. The first
    /// is an ordinary service without a flag and stores what it is given
    /// through the handle it starts with; the second opens a database by
    /// its number.
    Open,
    /// A request to `idxown` on thread 3, and a call to a service beside
    /// it (not privileged) that reads `idxown`'s count in `events3` from
    /// the transaction and makes a request to `idxb` with it. True: the
    /// service asks to write there.
    Outside(bool),
    /// The standard four, with `idxlib` (`rust/test_indexer`, built with
    /// the service library) in the place of `idxa`.
    Library,
    /// This many requests, to this thread and service, with this gas.
    Requests(u32, u32, &'static str, u64),
    /// A request to `idxa`, then one to `idxb` whose value is what four
    /// reads of the table of failed events of `events3` gave (the size
    /// found, or -1); a transaction with an action then makes one to
    /// `idxfail`.
    Expiry,
    /// The standard four without the one to `idxfail`: nothing fails.
    Three,
    /// A request to `idxa` alone, with a key of this many bytes.
    Key(u32),
    /// A request to `idxa` alone whose value argument is this pointer and
    /// this length, with these flags (`transact` has one page of memory).
    Span(u32, u32, u32),
    /// Two requests to `idxa` on thread 3 with this gas each; the
    /// transaction then fails unless `indexGasStated` says the third.
    Stated(u64, u64, u64),
    /// Two requests to `idxmem` on thread 2 and one to `idxmemf` on
    /// thread 3, which keep counters in their memory. A transaction with
    /// an action fails after it has made them.
    Memory,
    /// The chain of the recorded blocks (`recorded_blocks_vectors`): a
    /// request to `idxa` on thread 3, to `idxb` on thread 2 (its value is
    /// what the transaction read in `events3`), to `idxfail` on thread 3
    /// and to `idxtree`, which cannot fail, on thread 1. A transaction
    /// with an action also writes the row of the configuration that
    /// names `idxtree` as the root service (`transact` is privileged).
    Recorded,
    /// `transact` hashes with the host function `sha256` in every
    /// transaction ([`hashing`]) and makes a request to `idxsha` on thread
    /// 3, which hashes too, and one to `idxshabad` on thread 2, which
    /// expects a digest that is not the hash and so fails.
    Sha,
    /// `transact` calls `getSequence` twice in every transaction and
    /// makes a request to `idxseq` on thread 2 whose value is the two
    /// numbers and a byte: 1 from a transaction with an action. `idxseq`
    /// ([`sequencing`]) calls `getSequence` twice too and fails if the
    /// byte is 1. A transaction with a large action fails after all that.
    Sequence,
    /// As [`Load::Sequence`], but `idxseq` is [`sharing`]: it takes its
    /// whole share of sequence numbers for every event, and one number
    /// more if the byte is 1.
    SequenceShare,
    /// The two handles a service starts with (gofractally/psibase#3406).
    /// Three requests on thread 3: to the account beside `idxzero`, to
    /// `idxzero` and to `idxone` ([`starting`]); and a call of `idxzero`
    /// in the transaction. None of the three calls a service.
    Starting,
    /// A request to `idxa`; and `transact`, which is privileged and so may
    /// open a database by its number, writes the write-only database
    /// (`events0`) by the size of the transaction's action: with 1,000
    /// bytes a put of the first key above the table of failed events,
    /// with 1,600 a put of a key of that table, with 2,200 a remove of
    /// that key.
    Events0,
}

/// A `transact` that, for every transaction, reads the count row of
/// `events3` and makes the index requests of `load`.
fn transact(load: Load) -> Vec<u8> {
    if load == Load::Sha {
        return hashing(
            false,
            &[
                (1_000_000_000, 3, "idxsha"),
                (1_000_000_000, 2, "idxshabad"),
            ],
        );
    }
    let request_to = |gas: u64,
                      thread: u32,
                      service: AccountNumber,
                      key: (u32, u32),
                      value: (u32, u32)| {
        format!(
            "(call $indexEvent (i64.const {gas}) (i32.const {thread}) (i64.const {}) (i32.const {}) (i32.const {}) (i32.const {}) (i32.const {}) (i32.const 0))",
            service.value as i64, key.0, key.1, value.0, value.1
        )
    };
    let request = |gas: u64, thread: u32, service: &str, key: (u32, u32), value: (u32, u32)| {
        request_to(gas, thread, account(service), key, value)
    };
    let second = 1_000_000_000u64;
    let a = match load {
        Load::Memory => request(second, 2, "idxmem", (32, 2), (40, 5)),
        Load::Slow => request(1_000_000, 2, "idxslow", (32, 2), (40, 5)),
        Load::Calls(caller) => request(second, 3, caller, (32, 2), (40, 5)),
        Load::Fails(len) => request(second, 3, "idxfail", (48, 1), (2048, len)),
        Load::RootValue(len) => request(0, 1, "idxroot", (32, 2), (2048, len)),
        Load::Tree(..) | Load::Rooting(_) => request(0, 1, "idxtree", (32, 2), (40, 5)),
        Load::Open | Load::Outside(_) => request(second, 3, "idxown", (32, 2), (40, 5)),
        Load::Library => request(second, 3, "idxlib", (32, 2), (40, 5)),
        Load::Requests(_, thread, service, gas) => request(gas, thread, service, (32, 2), (40, 5)),
        Load::Bench(_) => request(1 << 50, 3, "idxbench", (32, 2), (40, 5)),
        Load::SlowIfAction => request(0, 1, "idxroot", (32, 2), (40, 5)),
        // (zeros, clear of where the transaction is placed)
        Load::Key(len) => request(second, 3, "idxa", (8192, len), (40, 5)),
        Load::Stated(first, _, _) => request(first, 3, "idxa", (32, 2), (40, 5)),
        Load::Starting => request_to(second, 3, beside("idxzero", 1), (32, 2), (40, 5)),
        Load::Span(ptr, len, flags) => {
            let call = request(second, 3, "idxa", (32, 2), (ptr, len));
            let end = "(i32.const 0))";
            assert!(call.ends_with(end));
            format!("{}(i32.const {flags}))", &call[..call.len() - end.len()])
        }
        _ => request(second, 3, "idxa", (32, 2), (40, 5)),
    };
    let reader = beside("idxown", if load == Load::Outside(true) { 2 } else { 1 });
    let mut rest = String::new();
    let mut more_data = String::new();
    if let Load::Requests(count, thread, service, gas) = load {
        for _ in 1..count {
            rest += &format!(
                "(drop {})\n",
                request(gas, thread, service, (32, 2), (40, 5))
            );
        }
    } else if load == Load::Expiry {
        // (the table's prefix is 11 zero bytes: at 352; and at 368 ten
        // of them and a 1, the first key above the table)
        // The first row of the table, its last, and the last below the
        // key above it with ten bytes of the prefix: each by a scan of
        // one row (`$scan`: the row's size, or -1)
        rest += "(i32.store (i32.const 400) (call $scan (local.get $h) (i32.const 352) (i32.const 11) (i32.const 368) (i32.const 11) (i32.const 0)))\n";
        rest += "(i32.store (i32.const 404) (call $scan (local.get $h) (i32.const 352) (i32.const 11) (i32.const 368) (i32.const 11) (i32.const 1)))\n";
        rest += "(i32.store (i32.const 408) (call $scan (local.get $h) (i32.const 352) (i32.const 10) (i32.const 368) (i32.const 11) (i32.const 1)))\n";
        rest += &format!(
            "(i32.store (i32.const 412) (i32.wrap_i64 (call $kvGet (local.get $h) (i32.const 320) (i32.const {}) (i32.const 5300) (i32.const 600) (i32.const 0))))\n",
            psio::to_key(&psibase::failed_index_event_key(3, 2)).len()
        );
        rest += &format!(
            "(drop {})\n",
            request(second, 2, "idxb", (48, 1), (400, 16))
        );
        rest += &format!(
            "(if (i32.gt_u (local.get $size) (i32.const 800)) (then (drop {})))\n",
            request(second, 3, "idxfail", (48, 1), (40, 5))
        );
    } else if load == Load::Open {
        rest += &format!(
            "(drop {})\n",
            request(second, 3, "idxnum", (48, 1), (40, 5))
        );
    } else if let Load::Outside(_) = load {
        // (a call to the service that reads `idxown`'s rows from outside)
        rest += &format!(
            "(if (i64.lt_s (call $call (i64.const {}) (i64.const {}) (i64.const {}) (i32.const 0) (i32.const 0) (i64.const 0) (i32.const 5300) (i32.const 64)) (i64.const 0)) (then unreachable))\n",
            psibase::TRANSACTION_SERVICE.value as i64,
            reader.value as i64,
            psibase::MethodNumber::from("read").value as i64,
        );
    } else if load == Load::Recorded {
        rest += &format!(
            "(drop {})\n",
            request(second, 2, "idxb", (208, 4), (200, 4))
        );
        rest += &format!(
            "(drop {})\n",
            request(second, 3, "idxfail", (48, 1), (40, 5))
        );
        rest += &format!("(drop {})\n", request(0, 1, "idxtree", (49, 1), (40, 5)));
        let row = psibase::IndexConfigRow {
            eventRootService: account("idxtree"),
            ..Default::default()
        };
        let (key, key_len) = escaped(&psio::to_key(&row.key()));
        let (value, value_len) = escaped(&psio::to_pssz(&row));
        more_data +=
            &format!("(data (i32.const 3000) \"{key}\")\n(data (i32.const 3100) \"{value}\")\n");
        rest += &format!(
            "(if (i32.gt_u (local.get $size) (i32.const 800)) (then (call $kvPut (call $kvOpen (i32.const {native}) (i32.const 0) (i32.const 0) (i32.const 2)) (i32.const 3000) (i32.const {key_len}) (i32.const 3100) (i32.const {value_len}))))\n",
            native = DbId::Native as u32,
        );
    } else if load == Load::Starting {
        rest += &format!(
            "(drop {})\n",
            request(second, 3, "idxzero", (48, 1), (40, 5))
        );
        rest += &format!(
            "(drop {})\n",
            request(second, 3, "idxone", (48, 1), (40, 5))
        );
        // (and `idxzero` is called in the transaction itself)
        rest += &format!(
            "(if (i64.lt_s (call $call (i64.const {}) (i64.const {}) (i64.const {}) (i32.const 0) (i32.const 0) (i64.const 0) (i32.const 5300) (i32.const 64)) (i64.const 0)) (then unreachable))\n",
            psibase::TRANSACTION_SERVICE.value as i64,
            account("idxzero").value as i64,
            psibase::MethodNumber::from("put").value as i64,
        );
    } else if load == Load::Events0 {
        // (a key of the table of failed events is at 320; at 368 ten zero
        // bytes and a 1, the first key above the table; `hello` at 40)
        let open = format!(
            "(call $kvOpen (i32.const {}) (i32.const 0) (i32.const 0) (i32.const 2))",
            DbId::WriteOnly as u32
        );
        let in_table = format!(
            "{open} (i32.const 320) (i32.const {})",
            psio::to_key(&psibase::failed_index_event_key(3, 2)).len()
        );
        rest += &format!(
            "(if (i32.gt_u (local.get $size) (i32.const 2000))
               (then (call $kvRemove {in_table}))
               (else (if (i32.gt_u (local.get $size) (i32.const 1400))
                 (then (call $kvPut {in_table} (i32.const 40) (i32.const 5)))
                 (else (if (i32.gt_u (local.get $size) (i32.const 800))
                   (then (call $kvPut {open} (i32.const 368) (i32.const 11) (i32.const 40) (i32.const 5))))))))\n"
        );
    } else if load == Load::Memory {
        rest += &format!(
            "(drop {})\n",
            request(second, 2, "idxmem", (48, 1), (40, 5))
        );
        rest += &format!(
            "(drop {})\n",
            request(second, 3, "idxmemf", (48, 1), (40, 5))
        );
        // (a transaction without actions is far smaller)
        // (and one with a larger action never ends: the wall clock of the
        // node that produces stops it, after 1 ms)
        rest += "(if (i32.gt_u (local.get $size) (i32.const 1800)) (then (call $setMaxCpuTime (i64.const 1000000)) (loop $l (br $l))))\n";
        rest += "(if (i32.gt_u (local.get $size) (i32.const 800)) (then unreachable))\n";
    } else if !matches!(
        load,
        Load::One
            | Load::Key(_)
            | Load::Span(..)
            | Load::Stated(..)
            | Load::Slow
            | Load::Calls(_)
            | Load::Expiry
            | Load::Fails(_)
            | Load::RootValue(_)
            | Load::Tree(..)
            | Load::Rooting(_)
            | Load::Open
            | Load::Outside(_)
            | Load::Requests(..)
            | Load::Bench(_)
            | Load::SlowIfAction
            | Load::Sequence
            | Load::SequenceShare
            | Load::Starting
    ) {
        // B: its key is A's event number, its value what was read
        rest += &format!(
            "(drop {})\n",
            request(second, 2, "idxb", (208, 4), (200, 4))
        );
        if load != Load::Three {
            rest += &format!(
                "(drop {})\n",
                request(second, 3, "idxfail", (48, 1), (40, 5))
            );
        }
        rest += &format!("(drop {})\n", request(0, 1, "idxroot", (49, 1), (40, 5)));
    }
    if matches!(load, Load::Sequence | Load::SequenceShare) {
        rest += "(i64.store (i32.const 400) (call $getSequence))\n";
        rest += "(i64.store (i32.const 408) (call $getSequence))\n";
        rest += "(i32.store8 (i32.const 416) (i32.gt_u (local.get $size) (i32.const 400)))\n";
        rest += &format!(
            "(drop {})\n",
            request(second, 2, "idxseq", (48, 1), (400, 17))
        );
        rest += "(if (i32.gt_u (local.get $size) (i32.const 800)) (then unreachable))\n";
    }
    if load == Load::SlowIfAction {
        rest += &format!(
            "(if (i32.gt_u (local.get $size) (i32.const 800)) (then (drop {})))\n",
            request(20_000_000, 2, "idxslow", (48, 1), (40, 5))
        );
    }
    if let Load::Stated(_, gas, sum) = load {
        rest += &format!("(drop {})\n", request(gas, 3, "idxa", (32, 2), (40, 5)));
        rest += &format!(
            "(if (i64.ne (call $indexGasStated) (i64.const {})) (then unreachable))\n",
            sum as i64
        );
    }
    if load == Load::Billed {
        rest += "(i64.store (i32.const 400) (call $indexGasStated))\n";
        rest += &format!(
            "(drop {})\n",
            request(999_999, 2, "idxb", (48, 1), (400, 8))
        );
    }
    if load == Load::WithSlow {
        rest += &format!(
            "(drop {})\n",
            request(20_000_000, 2, "idxslow", (50, 1), (40, 5))
        );
    }
    assemble(format!(
        r#"
(module
  {IMPORTS}
  {more_imports}
  (memory (export "memory") 1)
  (data (i32.const 16) "n")
  (data (i32.const 32) "k1")
  (data (i32.const 40) "hello")
  (data (i32.const 48) "frs")
  (data (i32.const 224) "{count_key}")
  (data (i32.const 320) "{failed_key}")
  (data (i32.const 378) "\01")
  {more_data}
  ;; One row of a range, from its start or (flags 1) from its end: the
  ;; size of its value, or -1 if the range has no row
  (func $scan (param $h i32) (param $lo i32) (param $lolen i32) (param $hi i32) (param $hilen i32) (param $flags i32) (result i32)
    (i32.store align=1 (i32.const 5017) (i32.const -1))
    (drop (call $kvScan (local.get $h) (local.get $lo) (local.get $lolen) (local.get $hi) (local.get $hilen)
            (local.get $flags) (i32.const 5000) (i32.const 256) (i32.const 1) (i32.const 0)))
    (i32.load align=1 (i32.const 5017)))
  (func $called (param i64 i64 i32))
  (func (export "processTransaction") (param $at i32) (param $size i32)
    (local $h i32)
    ;; What `events3` holds now: the count of `idxa`, or -1
    (i32.store (i32.const 200) (i32.const -1))
    (local.set $h (call $kvOpen (i32.const {events1}) (i32.const 0) (i32.const 0) (i32.const 1)))
    (drop (call $kvGet (local.get $h) (i32.const 224) (i32.const 9) (i32.const 200) (i32.const 4) (i32.const 0)))
    (i32.store (i32.const 208) {a})
    {rest}))
"#,
        events1 = DbId::Events3 as u32,
        more_imports = if matches!(load, Load::Sequence | Load::SequenceShare) {
            GET_SEQUENCE
        } else {
            ""
        },
        // (`idxa`'s count, by the key it has in the database)
        count_key = escaped(&key_of("idxa", b"n")).0,
        failed_key = psio::to_key(&psibase::failed_index_event_key(3, 2))
            .iter()
            .map(|byte| format!("\\{byte:02x}"))
            .collect::<String>(),
    ))
}

/// An index service that counts its events in a global and in its memory
/// and stores both counts for each event, under `e` and the number of
/// rows before it. `fail_at`: it fails, after it has stored, when its
/// count is that.
fn remembering(_db: DbId, fail_at: Option<u32>) -> Vec<u8> {
    let fail = match fail_at {
        Some(count) => {
            format!("(if (i32.eq (global.get $g) (i32.const {count})) (then unreachable))")
        }
        None => String::new(),
    };
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 1)
  (global $g (mut i32) (i32.const 0))
  (data (i32.const 16) "n")
  (func $called (param i64 i64 i32)
    (i32.store (i32.const 24) (i32.const 0))
    (drop (call $kvGet (i32.const 0) (i32.const 16) (i32.const 1) (i32.const 24) (i32.const 4) (i32.const 0)))
    (global.set $g (i32.add (global.get $g) (i32.const 1)))
    (i32.store (i32.const 100) (global.get $g))
    (i32.store (i32.const 104) (i32.add (i32.load (i32.const 104)) (i32.const 1)))
    (i32.store8 (i32.const 23) (i32.const 101))
    (call $kvPut (i32.const 0) (i32.const 23) (i32.const 5) (i32.const 100) (i32.const 8))
    (i32.store (i32.const 24) (i32.add (i32.load (i32.const 24)) (i32.const 1)))
    (call $kvPut (i32.const 0) (i32.const 16) (i32.const 1) (i32.const 24) (i32.const 4))
    {fail}))
"#,
    ))
}

/// The import of `getSequence`, for the services of [`Load::Sequence`]
/// alone: the other services are as the recorded vectors have them.
const GET_SEQUENCE: &str = r#"(import "env" "getSequence" (func $getSequence (result i64)))"#;

/// An index service that calls `getSequence` twice for every event and
/// stores the two numbers under `s` and the count of the events before
/// (kept in row `n`), and the action it was given under `e` and that
/// count. It fails, after all of that, if the last byte of the action
/// (the last of the event's value) is 1.
fn sequencing() -> Vec<u8> {
    assemble(format!(
        r#"
(module
  {IMPORTS}
  {GET_SEQUENCE}
  (memory (export "memory") 2)
  (data (i32.const 16) "n")
  (func $called (param $self i64) (param $sender i64) (param $size i32)
    (i32.store (i32.const 24) (i32.const 0))
    (drop (call $kvGet (i32.const 0) (i32.const 16) (i32.const 1) (i32.const 24) (i32.const 4) (i32.const 0)))
    (i64.store (i32.const 64) (call $getSequence))
    (i64.store (i32.const 72) (call $getSequence))
    (i32.store8 (i32.const 23) (i32.const 115))
    (call $kvPut (i32.const 0) (i32.const 23) (i32.const 5) (i32.const 64) (i32.const 16))
    (i32.store8 (i32.const 23) (i32.const 101))
    (call $kvPut (i32.const 0) (i32.const 23) (i32.const 5) (i32.const 1024) (local.get $size))
    (i32.store (i32.const 24) (i32.add (i32.load (i32.const 24)) (i32.const 1)))
    (call $kvPut (i32.const 0) (i32.const 16) (i32.const 1) (i32.const 24) (i32.const 4))
    (if (i32.eq (i32.load8_u (i32.add (i32.const 1023) (local.get $size))) (i32.const 1))
      (then unreachable))))
"#,
    ))
}

/// An index service that calls `getSequence` 1,024 times for every event
/// (the share of one index request, gofractally/psibase#2655), and once
/// more if the last byte of the action (the last of the event's value) is
/// 1. It stores the first number and the 1,024th under `s` and the count
/// of the events before (kept in row `n`).
fn sharing() -> Vec<u8> {
    assemble(format!(
        r#"
(module
  {IMPORTS}
  {GET_SEQUENCE}
  (memory (export "memory") 2)
  (data (i32.const 16) "n")
  (func $called (param $self i64) (param $sender i64) (param $size i32)
    (local $left i32)
    (i32.store (i32.const 24) (i32.const 0))
    (drop (call $kvGet (i32.const 0) (i32.const 16) (i32.const 1) (i32.const 24) (i32.const 4) (i32.const 0)))
    (i64.store (i32.const 64) (call $getSequence))
    (local.set $left (i32.const 1022))
    (loop $l
      (drop (call $getSequence))
      (local.set $left (i32.sub (local.get $left) (i32.const 1)))
      (br_if $l (local.get $left)))
    (i64.store (i32.const 72) (call $getSequence))
    (if (i32.eq (i32.load8_u (i32.add (i32.const 1023) (local.get $size))) (i32.const 1))
      (then (drop (call $getSequence))))
    (i32.store8 (i32.const 23) (i32.const 115))
    (call $kvPut (i32.const 0) (i32.const 23) (i32.const 5) (i32.const 64) (i32.const 16))
    (i32.store (i32.const 24) (i32.add (i32.load (i32.const 24)) (i32.const 1)))
    (call $kvPut (i32.const 0) (i32.const 16) (i32.const 1) (i32.const 24) (i32.const 4))))
"#,
    ))
}

/// What a `remembering` service stored: for each event that did not fail,
/// its count in the global and its count in memory.
fn remembered(rows: &Map) -> Vec<(u32, u32)> {
    let rows = &scoped(rows);
    let count = rows
        .get(&b"n"[..])
        .map_or(0, |n| u32::from_le_bytes(n[..].try_into().unwrap()));
    (0..count)
        .map(|i| {
            let mut key = vec![b'e'];
            key.extend(i.to_le_bytes());
            let row = &rows[&key];
            (
                u32::from_le_bytes(row[..4].try_into().unwrap()),
                u32::from_le_bytes(row[4..8].try_into().unwrap()),
            )
        })
        .collect()
}

/// What `idxbench` can be made to do: a name, how many turns an event
/// makes, what it does once before them, and what it does each turn. `$h`
/// is the handle on its own rows (0, which it starts with), `$i` the turn;
/// a key of 8 bytes is at 1024 and a value at 65536.
const BENCH: &[(&str, u32, &str, &str)] = &[
    ("a turn of the loop and nothing else", 200_000, "", ""),
    ("kvOpenAt and kvClose", 5_000, "", "(call $kvClose (call $kvOpenAt (local.get $h) (i32.const 0) (i32.const 0) (i32.const 1)))"),
    (
        "kvPut, a new key each turn, value of 8 bytes",
        2_000,
        "",
        "(i32.store (i32.const 1028) (local.get $i)) (call $kvPut (local.get $h) (i32.const 1024) (i32.const 8) (i32.const 65536) (i32.const 8))",
    ),
    ("kvPut, one key, value of 8 bytes", 2_000, "", "(call $kvPut (local.get $h) (i32.const 1024) (i32.const 8) (i32.const 65536) (i32.const 8))"),
    ("kvPut, one key, value of 4,096 bytes", 2_000, "", "(call $kvPut (local.get $h) (i32.const 1024) (i32.const 8) (i32.const 65536) (i32.const 4096))"),
    ("kvPut, one key, value of 1 MiB", 20, "", "(call $kvPut (local.get $h) (i32.const 1024) (i32.const 8) (i32.const 65536) (i32.const 1048576))"),
    (
        "kvGet, value of 8 bytes",
        2_000,
        "(call $kvPut (local.get $h) (i32.const 1024) (i32.const 8) (i32.const 65536) (i32.const 8))",
        "(drop (call $kvGet (local.get $h) (i32.const 1024) (i32.const 8) (i32.const 1200000) (i32.const 8) (i32.const 0)))",
    ),
    (
        "kvGet, value of 4,096 bytes",
        2_000,
        "(call $kvPut (local.get $h) (i32.const 1024) (i32.const 8) (i32.const 65536) (i32.const 4096))",
        "(drop (call $kvGet (local.get $h) (i32.const 1024) (i32.const 8) (i32.const 1200000) (i32.const 8) (i32.const 0)))",
    ),
    (
        "kvGet, value of 4,096 bytes, all of it",
        2_000,
        "(call $kvPut (local.get $h) (i32.const 1024) (i32.const 8) (i32.const 65536) (i32.const 4096))",
        "(drop (call $kvGet (local.get $h) (i32.const 1024) (i32.const 8) (i32.const 1200000) (i32.const 4096) (i32.const 0)))",
    ),
    (
        "kvGet, value of 1 MiB",
        20,
        "(call $kvPut (local.get $h) (i32.const 1024) (i32.const 8) (i32.const 65536) (i32.const 1048576))",
        "(drop (call $kvGet (local.get $h) (i32.const 1024) (i32.const 8) (i32.const 1200000) (i32.const 8) (i32.const 0)))",
    ),
    (
        "kvGet, no such key",
        2_000,
        "",
        "(drop (call $kvGet (local.get $h) (i32.const 1024) (i32.const 8) (i32.const 1200000) (i32.const 8) (i32.const 0)))",
    ),
    (
        "kvScan of one row, value of 8 bytes",
        2_000,
        "(call $kvPut (local.get $h) (i32.const 1024) (i32.const 8) (i32.const 65536) (i32.const 8))",
        "(drop (call $kvScan (local.get $h) (i32.const 1024) (i32.const 8) (i32.const 0) (i32.const 0) (i32.const 0) (i32.const 1200000) (i32.const 256) (i32.const 1) (i32.const 8)))",
    ),
    (
        "kvScan of one row from the end, value of 8 bytes",
        2_000,
        "(call $kvPut (local.get $h) (i32.const 1024) (i32.const 8) (i32.const 65536) (i32.const 8))",
        "(drop (call $kvScan (local.get $h) (i32.const 1024) (i32.const 8) (i32.const 0) (i32.const 0) (i32.const 1) (i32.const 1200000) (i32.const 256) (i32.const 1) (i32.const 8)))",
    ),
    (
        "kvPut and kvRemove, value of 8 bytes",
        2_000,
        "",
        "(call $kvPut (local.get $h) (i32.const 1024) (i32.const 8) (i32.const 65536) (i32.const 8)) (call $kvRemove (local.get $h) (i32.const 1024) (i32.const 8))",
    ),
    // The hash, of zeros at 65536, written at 2048
    ("sha256, no bytes", 20_000, "", "(call $sha256 (i32.const 65536) (i32.const 0) (i32.const 2048))"),
    ("sha256, 65 bytes", 20_000, "", "(call $sha256 (i32.const 65536) (i32.const 65) (i32.const 2048))"),
    ("sha256, 170 bytes", 20_000, "", "(call $sha256 (i32.const 65536) (i32.const 170) (i32.const 2048))"),
    ("sha256, 1,100 bytes", 20_000, "", "(call $sha256 (i32.const 65536) (i32.const 1100) (i32.const 2048))"),
    ("sha256, 4,096 bytes", 5_000, "", "(call $sha256 (i32.const 65536) (i32.const 4096) (i32.const 2048))"),
    ("sha256, 1 MiB", 50, "", "(call $sha256 (i32.const 65536) (i32.const 1048576) (i32.const 2048))"),
];

fn bench(_db: DbId, case: usize) -> Vec<u8> {
    let (_, turns, before, each) = BENCH[case];
    // (only a case that hashes imports the hash: the others, and the
    // genesis of every other test, are what they were)
    let more = if each.contains("$sha256") {
        SHA256_IMPORT
    } else {
        ""
    };
    assemble(format!(
        r#"
(module
  {IMPORTS}
  {more}
  (memory (export "memory") 32)
  (data (i32.const 1024) "k")
  (func $called (param i64 i64 i32)
    ;; (`$h` is 0: the handle on its own rows)
    (local $h i32) (local $i i32)
    {before}
    (loop $next
      {each}
      (local.set $i (i32.add (local.get $i) (i32.const 1)))
      (br_if $next (i32.lt_u (local.get $i) (i32.const {turns}))))))
"#,
        before = before,
        each = each,
    ))
}

/// An index service that stores a row and then never ends.
fn slow(_db: DbId) -> Vec<u8> {
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 1)
  (data (i32.const 16) "y")
  (func $called (param i64 i64 i32)
    (call $kvPut (i32.const 0)
      (i32.const 16) (i32.const 1) (i32.const 16) (i32.const 1))
    (loop $forever (br $forever))))
"#,
    ))
}

/// For a live node (`psinode/live/index_requests_live.py`): an index
/// service that makes this many turns of a loop and then stores a row. It
/// is slow and it does not fail.
fn spinning(_db: DbId, turns: u64) -> Vec<u8> {
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 1)
  (data (i32.const 16) "s")
  (func $called (param i64 i64 i32)
    (local $i i64)
    (loop $turn
      (local.set $i (i64.add (local.get $i) (i64.const 1)))
      (br_if $turn (i64.lt_u (local.get $i) (i64.const {turns}))))
    (call $kvPut (i32.const 0) (i32.const 16) (i32.const 1) (i32.const 16) (i32.const 1))))
"#,
    ))
}

/// TEST ONLY, for a live chain: a privileged service whose every action
/// writes this configuration row to the native database. No package has
/// an action that names a root service yet.
fn configuring(row: &psibase::IndexConfigRow) -> Vec<u8> {
    let (key, key_len) = escaped(&psio::to_key(&row.key()));
    let (value, value_len) = escaped(&psio::to_pssz(row));
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 1)
  (data (i32.const 100) "{key}")
  (data (i32.const 1000) "{value}")
  (func $called (param i64 i64 i32)
    (call $kvPut (call $kvOpen (i32.const {native}) (i32.const 0) (i32.const 0) (i32.const 2))
      (i32.const 100) (i32.const {key_len}) (i32.const 1000) (i32.const {value_len}))))
"#,
        native = DbId::Native as u32,
    ))
}

/// TEST ONLY: a query service for the live run. Privileged, so the node
/// lets it open the `events` databases by number, read only (the real
/// `db` service does not open 17 to 19 yet). An action from the account
/// `prod` makes it register itself with the service `http` as the server
/// of its own subdomain (it has no resources to send a transaction of
/// its own). Whatever else it is asked
/// (`serveSys`, by the service `http`), it answers with a reply whose body is
/// 16 bytes, four numbers read from the index as of the head block: the
/// count of events and the count of blocks ended that the root service
/// keeps in `events1`, the count of `idxb` in `events2` and the count of
/// `idxa` in `events3` (`ff ff ff ff` for a row that is not there).
fn querying() -> Vec<u8> {
    let body = [0xeeu8; 16];
    let reply = psio::to_pssz(&Some(psibase::HttpReply {
        status: 200,
        contentType: "application/octet-stream".into(),
        body: body.to_vec(),
        headers: Vec::new(),
    }));
    // (the action it is called with is placed at `ACTION_AT`, 1024, and an
    // HTTP request is some kilobytes: the service's own bytes are far above)
    let body_at = 40000
        + reply
            .windows(16)
            .position(|bytes| bytes == body)
            .expect("the body");
    let reply: Vec<u8> = reply
        .iter()
        .map(|byte| if *byte == 0xee { 0xff } else { *byte })
        .collect();
    let (reply, reply_len) = escaped(&reply);
    let register_call;
    let (register, register_len) = {
        use psibase::ServiceWrapper;
        let action =
            psibase::services::http_server::Wrapper::pack().registerServer(account("idxquery"));
        register_call = format!(
            "(i64.const {}) (i64.const {})",
            action.service.value as i64, action.method.value as i64
        );
        escaped(&action.rawData)
    };
    let read: String = [
        (DbId::Events1, key_of("idxtree", b"n")),
        (DbId::Events1, key_of("idxtree", b"b")),
        (DbId::Events2, key_of("idxb", b"n")),
        (DbId::Events3, key_of("idxa", b"n")),
    ]
    .iter()
    .enumerate()
    .map(|(i, (db, key))| {
        let (key, key_len) = escaped(key);
        format!(
            "(data (i32.const {at}) \"{key}\")\n(func $read{i} (call $read (i32.const {db}) (i32.const {at}) (i32.const {key_len}) (i32.const {to})))\n",
            at = 100 + 20 * i,
            db = *db as u32,
            to = body_at + 4 * i,
        )
    })
    .collect();
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 1)
  (data (i32.const 40000) "{reply}")
  (data (i32.const 50000) "{register}")
  (func $read (param $db i32) (param $key i32) (param $len i32) (param $to i32)
    (local $h i32)
    (local.set $h (call $kvOpen (local.get $db) (i32.const 0) (i32.const 0) (i32.const 1)))
    (drop (call $kvGet (local.get $h) (local.get $key) (local.get $len) (local.get $to) (i32.const 4) (i32.const 0)))
    (call $kvClose (local.get $h)))
  {read}
  (func $called (param i64 i64 i32)
    (if (i64.eq (local.get 1) (i64.const {prod}))
      (then
        (if (i64.lt_s (call $call (local.get 0) {register_call} (i32.const 50000) (i32.const {register_len}) (i64.const 0) (i32.const 61000) (i32.const 64)) (i64.const 0)) (then unreachable))
        (return)))
    (call $read0) (call $read1) (call $read2) (call $read3)
    (call $setRetval (i32.const 40000) (i32.const {reply_len}))))
"#,
        prod = account("prod").value as i64,
    ))
}

/// Writes the services of the live run into the directory
/// `PSINODE_INDEX_LIVE_WASM` names (`psinode/live/index_requests_live.py`
/// says what each is for). The index services are ordinary services:
/// none has the privileged flag, and each has its rows through handle 0.
#[test]
#[ignore]
fn write_live_services() {
    let directory = std::path::PathBuf::from(
        std::env::var("PSINODE_INDEX_LIVE_WASM").expect("PSINODE_INDEX_LIVE_WASM"),
    );
    let turns: u64 = std::env::var("PSINODE_INDEX_LIVE_TURNS")
        .map_or(700_000_000, |turns| turns.parse().unwrap());
    // (a turn of its loop is 8 operators)
    let gas = 9 * turns + 1_000_000;
    let second = 1_000_000_000u64;
    let root = psibase::IndexConfigRow {
        eventRootService: account("idxtree"),
        ..Default::default()
    };
    // A service built with the service library (`rust/test_indexer`), if
    // the run has one.
    let library = std::env::var("PSINODE_INDEX_LIVE_LIB").ok();
    let mut asked = vec![
        (second, 3, "idxa"),
        (second, 2, "idxb"),
        (2_000_000, 3, "idxfail"),
        (0, 1, "idxtree"),
    ];
    if let Some(path) = &library {
        asked.push((second, 3, "idxlib"));
        std::fs::copy(path, directory.join("idxlib.wasm")).unwrap();
    }
    for (name, wasm) in [
        ("idxa", store(DbId::Events3, false)),
        ("idxb", store(DbId::Events2, false)),
        // (never ends: it fails when the gas its request stated is gone)
        ("idxfail", slow(DbId::Events3)),
        // (the root service: it cannot fail, and ends every block)
        ("idxtree", tree(0, 0)),
        ("idxslow", spinning(DbId::Events2, turns)),
        ("idxemit", emitting(&asked)),
        ("idxemits", emitting(&[(gas, 2, "idxslow")])),
        // (eight requests to the thread of the services that cannot fail:
        // one more than a transaction may make)
        ("idxemitr", emitting(&[(0, 1, "idxtree"); 8])),
        // (test only: names the root service)
        ("idxconf", configuring(&root)),
        // (test only: answers an HTTP query from the index)
        ("idxquery", querying()),
    ] {
        std::fs::write(directory.join(format!("{name}.wasm")), wasm).unwrap();
    }
    std::fs::write(directory.join("gas"), gas.to_string()).unwrap();
    // The data of the two `setcode::setFlags`: the root service cannot
    // fail; the test's writer of the configuration row is privileged.
    use psibase::ServiceWrapper;
    for (name, flags) in [
        ("idxtree", CodeRow::INDEX_CANNOT_FAIL),
        ("idxconf", CodeRow::IS_PRIVILEGED),
        ("idxquery", CodeRow::IS_PRIVILEGED),
    ] {
        let action = psibase::services::setcode::Wrapper::pack().setFlags(account(name), flags);
        std::fs::write(
            directory.join(format!("{name}.setFlags")),
            psio::hex::to_hex(&action.rawData),
        )
        .unwrap();
    }
    for (name, key) in [("idxb", "n"), ("idxa", "n")] {
        std::fs::write(
            directory.join(format!("{name}.count")),
            psio::hex::to_hex(key_of(name, key.as_bytes())),
        )
        .unwrap();
    }
    // The data of `transact::setSnapTime(1)`: the producers sign a state
    // checkpoint every second.
    let action = psibase::services::transact::Wrapper::pack().setSnapTime(1);
    std::fs::write(
        directory.join("setSnapTime"),
        psio::hex::to_hex(&action.rawData),
    )
    .unwrap();
    // (the keys of the rows the run looks for)
    std::fs::write(
        directory.join("idxtree.ends"),
        psio::hex::to_hex(key_of("idxtree", b"b")),
    )
    .unwrap();
    std::fs::write(
        directory.join("idxtree.count"),
        psio::hex::to_hex(key_of("idxtree", b"n")),
    )
    .unwrap();
    std::fs::write(
        directory.join("idxlib.prefix"),
        psio::hex::to_hex(psio::to_key(&account("idxlib"))),
    )
    .unwrap();
    std::fs::write(
        directory.join("status.key"),
        psio::hex::to_hex(psio::to_key(&psibase::status_key())),
    )
    .unwrap();
    std::fs::write(
        directory.join("native.db"),
        (DbId::Native as u32).to_string(),
    )
    .unwrap();
    std::fs::write(
        directory.join("failed.prefix"),
        psio::hex::to_hex(psio::to_key(&psibase::failed_index_event_prefix())),
    )
    .unwrap();
}

/// An index service that makes the call a service's library made for its
/// own tables before every service started with its two handles
/// (gofractally/psibase#3406): `db::open` of the `service` database under
/// `prefix`, to read and write. On an index thread the node answered that
/// one call itself. It answers none now.
fn opening(prefix: &[u8]) -> Vec<u8> {
    use psibase::ServiceWrapper;
    let action = psibase::services::db::Wrapper::pack().open(DbId::Service, prefix.to_vec(), 3);
    let (bytes, len) = escaped(&action.rawData);
    let to = format!(
        "(i64.const {}) (i64.const {})",
        action.service.value as i64, action.method.value as i64
    );
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 1)
  (data (i32.const 2000) "{bytes}")
  (func $called (param i64 i64 i32)
    (drop (call $call (local.get 0) {to} (i32.const 2000) (i32.const {len}) (i64.const 0) (i32.const 61000) (i32.const 64)))))
"#,
    ))
}

/// A service that calls nobody and names no handle but the two it starts
/// with (gofractally/psibase#3406). `beside`: the last byte of the account
/// beside it, whose row `s` it reads through handle 1.
///
/// Given an index event it puts row `e` through handle 0, reads the row
/// `s` of the account beside it through handle 1, and keeps what that
/// read answered as row `r` (the size in 8 bytes, then 8 bytes of the
/// value). Before that it calls `importHandles` and fails unless the list
/// is empty (no bytes): nothing can have been handed to an index service.
/// Called by any other method (in a transaction) it puts row `t` through
/// handle 0.
fn starting(beside: u8) -> Vec<u8> {
    let method_at = method_at();
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 1)
  (data (i32.const 16) "etr")
  (data (i32.const 20) "\{beside:02x}s")
  (func $called (param i64 i64 i32)
    (if (i64.eq (i64.load (i32.const {method_at})) (i64.const {index}))
      (then
        (if (i64.ne (call $importHandles (i32.const 61000) (i32.const 256)) (i64.const 0)) (then unreachable))
        (call $kvPut (i32.const 0) (i32.const 16) (i32.const 1) (i32.const 16) (i32.const 1))
        (i64.store (i32.const 64)
          (call $kvGet (i32.const 1) (i32.const 20) (i32.const 2) (i32.const 72) (i32.const 8) (i32.const 0)))
        (call $kvPut (i32.const 0) (i32.const 18) (i32.const 1) (i32.const 64) (i32.const 16)))
      (else
        (call $kvPut (i32.const 0) (i32.const 17) (i32.const 1) (i32.const 17) (i32.const 1))))))
"#,
        index = psibase::MethodNumber::from("index").value as i64,
    ))
}

/// An index service that puts row `key` through this handle, of the two a
/// service starts with, and calls nobody.
fn putting(handle: u32, key: &str) -> Vec<u8> {
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 1)
  (data (i32.const 16) "{key}")
  (func $called (param i64 i64 i32)
    (call $kvPut (i32.const {handle}) (i32.const 16) (i32.const {len}) (i32.const 16) (i32.const {len}))))
"#,
        len = key.len(),
    ))
}

/// An index service that calls another service (`idxa`).
fn calling(caller: &str) -> Vec<u8> {
    let _ = caller;
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 1)
  (func $called (param i64 i64 i32)
    (drop (call $call (local.get 0) (i64.const {idxa}) (i64.const {index})
            (i32.const 0) (i32.const 0) (i64.const 0) (i32.const 61000) (i32.const 64)))))
"#,
        idxa = account("idxa").value as i64,
        index = psibase::MethodNumber::from("index").value as i64,
    ))
}

/// An index service that opens a database by its number.
fn numbering(db: DbId) -> Vec<u8> {
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 1)
  (func $called (param i64 i64 i32)
    (drop (call $kvOpen (i32.const {db}) (i32.const 0) (i32.const 0) (i32.const 3)))))
"#,
        db = db as u32,
    ))
}

/// A root service that counts its events in row `n` and reports the count
/// as its root (in the first four bytes) at every event. It also counts
/// its events in a global, and the event that makes that count `fails_at`
/// fails, after it has stored the new count and reported it. Its
/// `endBlock` does nothing.
fn rooting(fails_at: u32) -> Vec<u8> {
    let method_at = method_at();
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 2)
  (global $seen (mut i32) (i32.const 0))
  (data (i32.const 16) "n")
  (func $called (param i64 i64 i32)
    (if (i64.eq (i64.load (i32.const {method_at})) (i64.const {end_block})) (then (return)))
    (global.set $seen (i32.add (global.get $seen) (i32.const 1)))
    (i32.store (i32.const 64) (i32.const 0))
    (drop (call $kvGet (i32.const 0) (i32.const 16) (i32.const 1) (i32.const 64) (i32.const 4) (i32.const 0)))
    (i32.store (i32.const 64) (i32.add (i32.load (i32.const 64)) (i32.const 1)))
    (call $kvPut (i32.const 0) (i32.const 16) (i32.const 1) (i32.const 64) (i32.const 4))
    (call $indexSetRoot (i32.const 64) (i32.const 32))
    (if (i32.eq (global.get $seen) (i32.const {fails_at})) (then unreachable))))
"#,
        end_block = psibase::MethodNumber::from("endBlock").value as i64,
    ))
}

/// A STAND-IN for the `db` service, for reads of an `events` database
/// from outside an index thread (`packages/system/Db` does not open them
/// yet). It gives its caller a handle of `events3` under the first 7
/// bytes of the caller's account: `Db::open`'s rule for a read. For the
/// caller whose account ends in 2 it asks the node for a handle to write.
/// It does not read its arguments.
fn opener() -> Vec<u8> {
    let marker = 0xdead_beefu32;
    let list = psio::to_pssz(&vec![marker]);
    let handle_at = 400
        + list
            .windows(4)
            .position(|bytes| bytes == marker.to_le_bytes())
            .unwrap();
    let (list, list_len) = escaped(&list);
    let key: String = (0..7)
        .map(|i| {
            format!(
                "(i64.store8 (i32.const {}) (i64.shr_u (local.get 1) (i64.const {})))\n",
                100 + i,
                56 - 8 * i
            )
        })
        .collect();
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 1)
  (data (i32.const 400) "{list}")
  (func $called (param i64 i64 i32)
    {key}
    (i32.store (i32.const {handle_at})
      (call $kvOpen (i32.const {db}) (i32.const 100) (i32.const 7)
        (select (i32.const 3) (i32.const 1) (i64.eq (i64.and (local.get 1) (i64.const 255)) (i64.const 2)))))
    (call $exportHandles (i32.const 400) (i32.const {list_len}))
    (call $setRetval (i32.const 300) (i32.const 4))))
"#,
        db = DbId::Events3 as u32,
    ))
}

/// A service without a flag that reads, in a transaction, the count
/// `idxown` keeps in `events3` (the row `n` under `idxown`'s account),
/// through the opener, and makes a request to `idxb` with what it read
/// (-1: no such row). `me`: its account, beside `idxown`'s.
fn reading(me: AccountNumber) -> Vec<u8> {
    use psibase::ServiceWrapper;
    let own = psio::to_key(&account("idxown"));
    let action = psibase::services::db::Wrapper::pack().open(DbId::Events3, own[..7].to_vec(), 1);
    let _ = me;
    let (bytes, len) = escaped(&action.rawData);
    let to = format!(
        "(i64.const {}) (i64.const {})",
        action.service.value as i64, action.method.value as i64
    );
    let (key, _) = escaped(&[own[7], b'n']);
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 1)
  (data (i32.const 32) "k1")
  (data (i32.const 2000) "{bytes}")
  (data (i32.const 2300) "{key}")
  (func $called (param i64 i64 i32)
    (local $size i32) (local $h i32)
    (if (i64.lt_s (call $call (local.get 0) {to} (i32.const 2000) (i32.const {len}) (i64.const 0) (i32.const 61000) (i32.const 64)) (i64.const 0)) (then unreachable))
    (local.set $size (i32.wrap_i64 (call $importHandles (i32.const 61000) (i32.const 256))))
    (local.set $h (i32.load (i32.add (i32.const 60996) (local.get $size))))
    (i32.store (i32.const 200) (i32.const -1))
    (drop (call $kvGet (local.get $h) (i32.const 2300) (i32.const 2) (i32.const 200) (i32.const 4) (i32.const 0)))
    (drop (call $indexEvent (i64.const 1000000000) (i32.const 2) (i64.const {idxb}) (i32.const 32) (i32.const 2) (i32.const 200) (i32.const 4) (i32.const 0)))))
"#,
        idxb = account("idxb").value as i64,
    ))
}

/// The table of failed events of an `events` database: for each row the
/// block, the event's number and the index service it was for.
fn failed_events(rows: &Map) -> Vec<(u32, u32, AccountNumber)> {
    let prefix = psio::to_key(&psibase::failed_index_event_prefix());
    rows.iter()
        .filter(|(key, _)| key.starts_with(&prefix))
        .map(|(key, value)| {
            let row: psibase::FailedIndexEventRow = psio::from_pssz(value).unwrap();
            assert_eq!(*key, psio::to_key(&row.key()));
            (row.blockNum, row.eventNum, row.service)
        })
        .collect()
}

fn signed(transaction: Transaction) -> SignedTransaction {
    SignedTransaction {
        transaction: psio::pssz::Nested::new(&transaction).unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    }
}

fn genesis(load: Load) -> SignedTransaction {
    let service = |name: &str, flags: u64, code: Vec<u8>| {
        GenesisService::of_module(account(name), flags, 1, &code)
    };
    let privileged = CodeRow::IS_PRIVILEGED;
    let data = GenesisActionData {
        debug: None,
        memo: String::new(),
        services: vec![
            GenesisService::of_module(psibase::TRANSACTION_SERVICE, privileged, 1, &transact(load)),
            // No index service has the privileged flag (but `idxnum`, which
            // is there to be refused): each has its rows through handle 0.
            service("idxa", 0, store(DbId::Events3, false)),
            service("idxb", 0, store(DbId::Events2, false)),
            service(
                "idxfail",
                0,
                failing(
                    DbId::Events3,
                    match load {
                        Load::Aborts => "(call $abortMessage (i32.const 16) (i32.const 1))",
                        Load::Returns => "",
                        _ => "unreachable",
                    },
                ),
            ),
            service(
                "idxroot",
                CodeRow::INDEX_CANNOT_FAIL,
                store(DbId::Events1, true),
            ),
            // (no privileged flag: handle 0 needs none)
            service(
                "idxtree",
                CodeRow::INDEX_CANNOT_FAIL,
                match load {
                    Load::Tree(trap_at, turns) => tree(trap_at, turns),
                    Load::Rooting(fails_at) => rooting(fails_at),
                    _ => tree(0, 0),
                },
            ),
            // (as `idxroot`, and not one that cannot fail)
            service("idxlate", 0, store(DbId::Events1, false)),
            service("idxslow", 0, slow(DbId::Events2)),
            service("idxcall", 0, calling("idxcall")),
            // (asks `db` for its own rows, as a service's library did
            // before the two handles)
            service("idxopens", 0, opening(&psio::to_key(&account("idxopens")))),
            // An ordinary service: no flag, and its rows through handle 0
            service("idxown", 0, store(DbId::Events3, false)),
            // (privileged, and names a database)
            service("idxnum", privileged, numbering(DbId::Events3)),
            // The stand-in for `db`, and two services beside `idxown`
            // that read its rows from outside
            service("db", privileged, opener()),
            GenesisService::of_module(beside("idxown", 1), 0, 1, &reading(beside("idxown", 1))),
            GenesisService::of_module(beside("idxown", 2), 0, 1, &reading(beside("idxown", 2))),
            service("idxmem", 0, remembering(DbId::Events2, None)),
            service("idxmemf", 0, remembering(DbId::Events3, Some(3))),
            service(
                "idxbench",
                0,
                bench(
                    DbId::Events3,
                    if let Load::Bench(case) = load {
                        case
                    } else {
                        0
                    },
                ),
            ),
        ],
    };
    let mut data = data;
    if load == Load::Sha {
        // (the flag of a verify service: proof verification runs no other.
        // And the accepting return: a run in the listed mode that ends
        // without it is a claim not accepted, so the two answer `true`
        // after their checks, in every kind of run)
        data.services.push(service(
            "idxsha",
            CodeRow::IS_VERIFY,
            hashing_checker(false),
        ));
        data.services.push(service(
            "idxshabad",
            CodeRow::IS_VERIFY,
            hashing_checker(true),
        ));
        // (code that a transaction's claim names by its hash: held by an
        // account, which needs no flag for it)
        data.services
            .push(service("idxshav", 0, hashing_checker(false)));
        data.services
            .push(service("idxshavbad", 0, hashing_checker(true)));
        // (and the same checks without the accepting return, which a claim
        // names to no avail)
        data.services
            .push(service("idxshamute", 0, hashing(false, &[])));
    }
    if load == Load::Sequence {
        data.services.push(service("idxseq", 0, sequencing()));
    }
    if load == Load::Starting {
        let sibling = beside("idxzero", 1);
        data.services
            .push(service("idxzero", 0, starting(psio::to_key(&sibling)[7])));
        data.services
            .push(GenesisService::of_module(sibling, 0, 1, &putting(0, "s")));
        data.services.push(service("idxone", 0, putting(1, "w")));
    }
    if load == Load::SequenceShare {
        data.services.push(service("idxseq", 0, sharing()));
    }
    if load == Load::Library {
        // A service built with the service library and not by this test
        data.services.push(service(
            "idxlib",
            0,
            std::fs::read(
                std::env::var("PSINODE_TEST_INDEXER_WASM").expect("PSINODE_TEST_INDEXER_WASM"),
            )
            .unwrap(),
        ));
    }
    signed(Transaction {
        tapos: Default::default(),
        actions: vec![Action {
            rawData: psio::to_pssz(&data),
            ..Default::default()
        }],
        claims: Vec::new(),
    })
}

/// A transaction that `transact` of [`Load::Memory`] fails, after it has
/// made its index requests.
fn failing_transaction(n: u32) -> SignedTransaction {
    signed(Transaction {
        tapos: Tapos {
            expiration: psibase::TimePointSec::from_ticks(i64::from(n)),
            ..Default::default()
        },
        actions: vec![Action {
            rawData: vec![0; 1000],
            ..Default::default()
        }],
        claims: Vec::new(),
    })
}

/// A transaction that `transact` of [`Load::Memory`] never ends, after it
/// has made its index requests.
fn endless_transaction(n: u32) -> SignedTransaction {
    signed(Transaction {
        tapos: Tapos {
            expiration: psibase::TimePointSec::from_ticks(i64::from(n)),
            ..Default::default()
        },
        actions: vec![Action {
            rawData: vec![0; 2000],
            ..Default::default()
        }],
        claims: Vec::new(),
    })
}

fn transaction(n: u32) -> SignedTransaction {
    signed(Transaction {
        tapos: Tapos {
            expiration: psibase::TimePointSec::from_ticks(i64::from(n)),
            ..Default::default()
        },
        actions: Vec::new(),
        claims: Vec::new(),
    })
}

/// Where a node does its index work.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Threads,
    Inline,
    /// No index threads at all (a tool).
    None,
}

struct Node {
    _scratch: Scratch,
    system_context: Rc<SystemContext>,
    shared: SharedDatabase,
    writer: WriterPtr,
    revision: ConstRevisionPtr,
    next: u32,
    /// What the last block's join gave: the combined root and each
    /// thread's.
    /// The root the last block's join gave for the header.
    last_root: Option<Checksum256>,
    /// The id of the node's last block.
    head_id: Option<Checksum256>,
}

/// At most four tests have nodes at one time. An open store keeps about
/// 145 MB of its files in memory whatever its sizing hints say (measured:
/// one test with two nodes peaks at 290 MB resident; all tests at once at
/// 3.9 GB, one after another at 0.7 GB, and the process's own memory stays
/// under 30 MB either way, so nothing leaks). On a machine short of memory
/// the full parallel run could not map its files.
struct Turn;
static TURNS: (std::sync::Mutex<usize>, std::sync::Condvar) =
    (std::sync::Mutex::new(4), std::sync::Condvar::new());
thread_local! {
    static TURN: std::cell::RefCell<Option<Turn>> = const { std::cell::RefCell::new(None) };
}
impl Turn {
    /// This test's turn, taken once and held until its thread ends.
    fn take() {
        TURN.with(|turn| {
            if turn.borrow().is_none() {
                let mut free = TURNS.0.lock().unwrap_or_else(|e| e.into_inner());
                while *free == 0 {
                    free = TURNS.1.wait(free).unwrap_or_else(|e| e.into_inner());
                }
                *free -= 1;
                *turn.borrow_mut() = Some(Turn);
            }
        });
    }
}
impl Drop for Turn {
    fn drop(&mut self) {
        *TURNS.0.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        TURNS.1.notify_one();
    }
}

impl Node {
    fn new(name: &str, mode: Mode) -> Node {
        Turn::take();
        Node::open(Scratch::new(name), mode, OpenMode::CreateNew)
    }

    /// The node stops and starts again on what it stored: a new process
    /// would have none of its instances, module caches or threads.
    fn restart(self, mode: Mode) -> Node {
        let Node {
            _scratch: scratch,
            system_context,
            shared,
            writer,
            revision,
            next,
            head_id,
            ..
        } = self;
        shared.set_head(&writer, revision).unwrap();
        drop(writer);
        drop(system_context);
        drop(shared);
        let mut node = Node::open(scratch, mode, OpenMode::ReadWrite);
        node.next = next;
        node.head_id = head_id;
        node
    }

    fn open(scratch: Scratch, mode: Mode, how: OpenMode) -> Node {
        let shared = SharedDatabase::open(
            &scratch.join("node"),
            &DatabaseConfig::with_sizes(1 << 28),
            how,
        )
        .unwrap();
        let system_context = Rc::new(SystemContext::new(
            shared.clone(),
            WasmCache::new(16, None).unwrap(),
        ));
        let watchdog = Arc::new(WatchdogManager::new());
        *system_context.watchdog_manager.borrow_mut() = Some(watchdog.clone());
        let spawn = match mode {
            Mode::Threads => {
                let database = shared.share();
                let watchdog = watchdog.clone();
                Some(Spawn::Threads(Arc::new(move |metered| {
                    let cache = if metered {
                        WasmCache::metered(16, None)?
                    } else {
                        WasmCache::new(16, None)?
                    };
                    let mut context = SystemContext::new(database.attach()?, cache);
                    context.trace = false;
                    if !metered {
                        *context.watchdog_manager.borrow_mut() = Some(watchdog.clone());
                    }
                    Ok(context)
                })))
            }
            Mode::Inline => {
                let database = shared.clone();
                Some(Spawn::Inline(Box::new(move |metered| {
                    let cache = if metered {
                        WasmCache::metered(16, None)?
                    } else {
                        WasmCache::new(16, None)?
                    };
                    let mut context = SystemContext::new(database.clone(), cache);
                    context.trace = false;
                    Ok(context)
                })))
            }
            Mode::None => None,
        };
        if let Some(spawn) = spawn {
            *system_context.index_threads.borrow_mut() = Some(Rc::new(IndexThreads::new(spawn)));
        }
        let writer = shared.create_writer();
        let revision = shared.get_head();
        Node {
            _scratch: scratch,
            system_context,
            shared,
            writer,
            revision,
            next: 0,
            last_root: None,
            head_id: None,
        }
    }

    /// The node makes a state delta of every block from here on and
    /// names it in the next header (kept in memory).
    fn with_deltas(mut self) -> Node {
        let deltas =
            psinode_native::state_deltas::StateDeltas::new(self.shared.share(), None).unwrap();
        *self.system_context.state_deltas.borrow_mut() = Some(Rc::new(deltas));
        self.head_id = None;
        self
    }
    fn deltas(&self) -> Rc<psinode_native::state_deltas::StateDeltas> {
        self.system_context.state_deltas.borrow().clone().unwrap()
    }

    /// The context of the node's next block. On a node that has state
    /// deltas the block's delta is made and its header names the node's
    /// own delta of the block before; on any other node a block that is
    /// applied (`given`) keeps what its header names.
    fn context(&self, producing: bool, given: Option<&Block>) -> Rc<BlockContext> {
        let bc = BlockContext::new(
            &self.system_context,
            self.revision.clone(),
            self.writer.clone(),
            producing,
        )
        .unwrap();
        bc.keep_ui_events.set(true);
        if self.system_context.state_deltas.borrow().is_some() {
            let previous = self.head_id.map(|id| self.deltas().reference(&id).unwrap());
            bc.make_state_delta(previous).unwrap();
        } else if let Some(given) = given {
            bc.make_state_delta(given.header.previousDelta).unwrap();
        }
        bc
    }

    fn threads(&self) -> Rc<IndexThreads> {
        self.system_context.index_threads.borrow().clone().unwrap()
    }

    /// The next block, being produced.
    fn begin(&self) -> Rc<BlockContext> {
        let bc = self.context(true, None);
        bc.start(None, AccountNumber::default(), 0, 0).unwrap();
        bc
    }

    fn finish(&mut self, bc: &BlockContext) -> (Block, Checksum256) {
        let (revision, id) = bc
            .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
            .unwrap();
        self.revision = revision;
        self.head_id = Some(id);
        self.last_root = bc
            .index_result
            .borrow()
            .as_ref()
            .and_then(|(root, _)| *root);
        (bc.current.borrow().clone(), id)
    }

    fn produce_genesis(&mut self, load: Load) -> (Block, Checksum256) {
        let bc = self.begin();
        let (trace, result) = bc.push_transaction(genesis(load), false, true);
        result.unwrap_or_else(|e| panic!("genesis: {e}\n{trace}"));
        self.finish(&bc)
    }

    /// Produces a block of `count` transactions.
    fn produce(&mut self, count: u32) -> (Block, Checksum256) {
        let bc = self.begin();
        for _ in 0..count {
            self.next += 1;
            let (trace, result) = bc.push_transaction(transaction(self.next), true, true);
            result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
        }
        self.finish(&bc)
    }

    /// Produces a block of these transactions at `time`.
    fn produce_at(
        &mut self,
        time: BlockTime,
        transactions: Vec<SignedTransaction>,
    ) -> (Block, Checksum256) {
        let bc = self.context(true, None);
        bc.start(Some(time), AccountNumber::default(), 0, 0)
            .unwrap();
        for transaction in transactions {
            let (trace, result) = bc.push_transaction(transaction, true, true);
            result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
        }
        self.finish(&bc)
    }

    /// Produces a block of `count` transactions at whose start the
    /// chain's configuration was set to `row` (as the node, not by a
    /// transaction).
    fn produce_setting(
        &mut self,
        row: &psibase::IndexConfigRow,
        count: u32,
    ) -> (Block, Checksum256) {
        let bc = self.begin();
        bc.db
            .kv_put(psibase::IndexConfigRow::DB, &row.key(), row)
            .unwrap();
        for _ in 0..count {
            self.next += 1;
            let (trace, result) = bc.push_transaction(transaction(self.next), true, true);
            result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
        }
        self.finish(&bc)
    }

    /// Applies a block another node produced.
    fn apply(&mut self, block: &Block) -> Result<Checksum256, String> {
        self.apply_setting(block, None)
    }

    /// Applies a block in which the chain's limits were set to `row` (the
    /// tests write the row as the node, not by a transaction).
    fn apply_setting(
        &mut self,
        block: &Block,
        row: Option<psibase::IndexConfigRow>,
    ) -> Result<Checksum256, String> {
        self.apply_changing(block, &|bc| {
            if let Some(row) = &row {
                bc.db
                    .kv_put(psibase::IndexConfigRow::DB, &row.key(), row)
                    .unwrap();
            }
        })
    }

    /// Applies a block, with the error as the node's fork database is
    /// given it.
    fn apply_typed(&mut self, block: &Block) -> Result<Checksum256, psinode_native::error::Error> {
        let bc = self.context(false, Some(block));
        bc.start_block(block.clone())?;
        bc.exec_all_in_block(None)?;
        let (revision, id) =
            bc.write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)?;
        self.revision = revision;
        self.head_id = Some(id);
        self.last_root = bc
            .index_result
            .borrow()
            .as_ref()
            .and_then(|(root, _)| *root);
        Ok(id)
    }

    /// Applies a block at whose start `change` was made to the chain's
    /// state (as the node, not by a transaction).
    fn apply_changing(
        &mut self,
        block: &Block,
        change: &dyn Fn(&BlockContext),
    ) -> Result<Checksum256, String> {
        let bc = self.context(false, Some(block));
        bc.start_block(block.clone()).map_err(|e| e.to_string())?;
        change(&bc);
        bc.exec_all_in_block(None).map_err(|e| e.to_string())?;
        let (revision, id) = bc
            .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
            .map_err(|e| e.to_string())?;
        self.revision = revision;
        self.head_id = Some(id);
        self.last_root = bc
            .index_result
            .borrow()
            .as_ref()
            .and_then(|(root, _)| *root);
        Ok(id)
    }

    /// Every row of an `events` database as of `revision`.
    fn rows_at(&self, revision: &ConstRevisionPtr, db: DbId) -> Map {
        let database = Database::new(self.shared.clone(), revision.clone());
        let _session = database.start_read().unwrap();
        let mut rows = Map::new();
        let mut key = Vec::new();
        while let Some(row) = database.kv_greater_equal_raw(db, &key, 0).unwrap() {
            key = row.key.clone();
            key.push(0);
            rows.insert(row.key, row.value);
        }
        rows
    }
    fn rows(&self, db: DbId) -> Map {
        self.rows_at(&self.revision, db)
    }
    /// The rows of `events3` (the ordinary services of most loads),
    /// `events2` and `events1` (the services that cannot fail).
    fn events(&self) -> [Map; 3] {
        [
            self.rows(DbId::Events3),
            self.rows(DbId::Events2),
            self.rows(DbId::Events1),
        ]
    }
}

/// What an index service was given: the arguments of `index`.
type Given = (
    AccountNumber,
    Vec<u8>,
    Option<Vec<u8>>,
    u32,
    u64,
    u32,
    BlockTime,
);

/// The actions a `store` service kept, in the order it was given them.
fn stored(rows: &Map) -> Vec<Given> {
    let rows = &scoped(rows);
    let count = rows
        .get(&b"n"[..])
        .map_or(0, |n| u32::from_le_bytes(n[..].try_into().unwrap()));
    (0..count)
        .map(|i| {
            let mut key = vec![b'e'];
            key.extend(i.to_le_bytes());
            let action: Action = psio::from_pssz(&rows[&key]).unwrap();
            assert_eq!(action.sender, AccountNumber::default());
            assert_eq!(action.method, psibase::MethodNumber::from("index"));
            psio::from_pssz::<Given>(&action.rawData).unwrap()
        })
        .collect()
}

/// The block's record of failed events: its count and the events marked.
fn record_of(block: &Block) -> Option<(u32, Vec<u32>)> {
    let record = block.failedEvents.as_ref()?;
    let (count, words) = unpack_record(record).ok()?;
    let failed = (0..count)
        .filter(|n| words[*n as usize / 64] >> (n % 64) & 1 != 0)
        .collect();
    Some((count, failed))
}

#[test]
fn threads_the_chain_thread_and_a_node_that_follows_reach_the_same_result() {
    const PER_BLOCK: u32 = 25;
    let mut threads = Node::new("threads", Mode::Threads);
    let mut inline = Node::new("inline", Mode::Inline);
    let mut follower = Node::new("follower", Mode::Threads);
    let mut follower_inline = Node::new("follower-inline", Mode::Inline);
    let mut tool = Node::new("tool", Mode::None);

    let (genesis_block, genesis_id) = threads.produce_genesis(Load::Standard);
    assert_eq!(inline.produce_genesis(Load::Standard).1, genesis_id);
    // (the genesis transaction does not run `transact`: no index requests)
    assert!(record_of(&genesis_block).is_none());
    for node in [&mut follower, &mut follower_inline, &mut tool] {
        assert_eq!(node.apply(&genesis_block).unwrap(), genesis_id);
    }

    for round in 0..4u32 {
        let (block, id) = threads.produce(PER_BLOCK);
        let (inline_block, inline_id) = inline.produce(PER_BLOCK);
        assert_eq!(id, inline_id, "block {round}");
        assert_eq!(block, inline_block);
        // The record: four requests a transaction, the third of each
        // (`idxfail`) failed and nothing else.
        let (count, failed) = record_of(&block).expect("a record");
        assert_eq!(count, 4 * PER_BLOCK);
        assert_eq!(
            failed,
            (0..PER_BLOCK).map(|t| 4 * t + 2).collect::<Vec<_>>()
        );
        // The header's event root is not the index threads' unless a node
        // is told so
        assert_eq!(block.header.eventMerkleRoot, [0u8; 32]);

        assert_eq!(follower.apply(&block).unwrap(), id);
        assert_eq!(follower_inline.apply(&block).unwrap(), id);
        // A node without index threads still checks the record and
        // reaches the same block
        assert_eq!(tool.apply(&block).unwrap(), id);

        let events = threads.events();
        assert_eq!(inline.events(), events, "block {round}");
        assert_eq!(follower.events(), events, "block {round}");
        assert_eq!(follower_inline.events(), events, "block {round}");
        assert!(tool.events().iter().all(Map::is_empty));

        let done = (round + 1) * PER_BLOCK;
        // `idxa`: every request, in event order; nothing of `idxfail`
        let a = stored(&events[0]);
        assert_eq!(a.len() as u32, done);
        assert!(
            !events[0].contains_key(&b"x"[..]),
            "a failed event left a row"
        );
        // The table of failed events: a row for each event the blocks'
        // records mark, in the database the event was for, and no other
        let failed: Vec<_> = (0..done)
            .map(|i| {
                (
                    3 + i / PER_BLOCK,
                    4 * (i % PER_BLOCK) + 2,
                    account("idxfail"),
                )
            })
            .collect();
        assert_eq!(failed_events(&events[0]), failed);
        assert!(failed_events(&events[1]).is_empty() && failed_events(&events[2]).is_empty());
        assert_eq!(events[0].len() as u32, done + 1 + done);
        for (i, given) in a.iter().enumerate() {
            let i = i as u32;
            assert_eq!(given.0, psibase::TRANSACTION_SERVICE);
            assert_eq!(given.1, b"k1");
            assert_eq!(given.2.as_deref(), Some(&b"hello"[..]));
            assert_eq!(given.3, 4 * (i % PER_BLOCK));
            assert_eq!(given.4, 1_000_000_000);
            assert_eq!(given.5, 3 + i / PER_BLOCK);
        }
        // `idxb`: the key is the number of the request before it, the
        // value what the transaction read in `events3`: the count as the
        // block before left it, the same for every transaction of a block
        // although thread 1 was at work on this block all along.
        let b = stored(&events[1]);
        assert_eq!(b.len() as u32, done);
        for (i, given) in b.iter().enumerate() {
            let i = i as u32;
            assert_eq!(given.1, (4 * (i % PER_BLOCK)).to_le_bytes());
            let before = i / PER_BLOCK * PER_BLOCK;
            let seen = if before == 0 { u32::MAX } else { before };
            assert_eq!(
                given.2.as_deref(),
                Some(&seen.to_le_bytes()[..]),
                "event {i}"
            );
        }
        // This chain names no root service: what `idxroot` reports is
        // not kept, and the header's root is not the index threads'
        for node in [&threads, &inline, &follower, &follower_inline] {
            assert_eq!(node.revision.block_id(), Some(&id));
            assert_eq!(node.last_root, None);
        }
    }
    let stats = threads.threads().stats();
    assert_eq!(stats.requests, 4 * 4 * u64::from(PER_BLOCK));
    assert_eq!(stats.failed, 4 * u64::from(PER_BLOCK));
    assert_eq!(follower.threads().stats().failed, 4 * u64::from(PER_BLOCK));
}

/// The chain's root service (`IndexConfigRow::eventRootService`): at the end of
/// every block, with or without an event for it, the node calls its
/// `endBlock` on thread 1, and the header's event root is the last root
/// the service reported in the block. The same on a node that produces
/// with threads or on the chain thread, on nodes that follow, and on a
/// node that applies the whole chain afterwards. Naming
/// the service holds from the block after the one that names it.
/// A block that is open when everything is dropped (the node thread
/// panicked in the middle of it) is the last to have the index threads.
/// Dropping it ends them: the block's logs are given up before the threads
/// are waited for.
#[test]
fn a_block_dropped_open_and_last_of_all_does_not_wait_for_its_index_threads() {
    let (done, ended) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut node = Node::new("dropped-open", Mode::Threads);
        node.produce_genesis(Load::Standard);
        node.produce(2);
        let bc = node.begin();
        node.next += 1;
        let (trace, result) = bc.push_transaction(transaction(node.next), true, true);
        result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
        drop(node);
        drop(bc);
        let _ = done.send(());
    });
    ended
        .recv_timeout(std::time::Duration::from_secs(60))
        .expect("the open block was dropped within 60 s");
}

#[test]
fn the_root_service_ends_every_block_and_its_root_is_the_headers() {
    let mut threads = Node::new("tree", Mode::Threads);
    let mut inline = Node::new("tree-inline", Mode::Inline);
    let mut follower = Node::new("tree-follower", Mode::Threads);
    let mut follower_inline = Node::new("tree-follower-inline", Mode::Inline);
    let load = Load::Tree(0, 0);
    let (genesis_block, _) = threads.produce_genesis(load);
    inline.produce_genesis(load);
    follower.apply(&genesis_block).unwrap();
    follower_inline.apply(&genesis_block).unwrap();
    let mut chain = vec![(genesis_block, None)];
    let row = psibase::IndexConfigRow {
        eventRootService: account("idxtree"),
        ..Default::default()
    };
    let root_of = |count: u32, ends: u32| {
        let mut root = [0u8; 32];
        root[..4].copy_from_slice(&count.to_le_bytes());
        root[4..8].copy_from_slice(&ends.to_le_bytes());
        root
    };
    let ends = |node: &Node| {
        scoped(&node.rows(DbId::Events1))
            .get(&b"b"[..])
            .map(|b| u32::from_le_bytes(b[..].try_into().unwrap()))
    };

    // The block that names the service is not ended by it, and its root
    // is not the service's (which reports one at each of its 2 events)
    let (block, id) = threads.produce_setting(&row, 2);
    assert_eq!(block.header.eventMerkleRoot, [0u8; 32]);
    assert_eq!((threads.last_root, ends(&threads)), (None, None));
    assert_eq!(inline.produce_setting(&row, 2).1, id);
    assert_eq!(
        follower.apply_setting(&block, Some(row.clone())).unwrap(),
        id
    );
    assert_eq!(
        follower_inline
            .apply_setting(&block, Some(row.clone()))
            .unwrap(),
        id
    );
    chain.push((block, Some(row.clone())));

    // From the next block on: 3 events, none, 1 event
    for (transactions, count, ended) in [(3, 5, 1), (0, 5, 2), (1, 6, 3)] {
        let (block, id) = threads.produce(transactions);
        assert_eq!(
            block.header.eventMerkleRoot,
            root_of(count, ended),
            "{transactions} transactions"
        );
        assert_eq!(
            threads.last_root,
            Some(root_of(count, ended)).map(Into::into)
        );
        assert_eq!(ends(&threads), Some(ended));
        // (the end of a block is not an event: nothing failed, so no
        // block has a record; the count of requests below has none of it)
        assert_eq!(record_of(&block), None);
        assert_eq!(inline.produce(transactions).1, id);
        assert_eq!(follower.apply(&block).unwrap(), id);
        assert_eq!(follower_inline.apply(&block).unwrap(), id);
        chain.push((block, None));
    }
    assert_eq!(threads.threads().stats().end_blocks, 3);
    assert_eq!(threads.threads().stats().requests, 6);
    // A node that takes the whole chain afterwards
    let mut replay = Node::new("tree-replay", Mode::Threads);
    for (block, setting) in &chain {
        replay.apply_setting(block, setting.clone()).unwrap();
    }
    for node in [&inline, &follower, &follower_inline, &replay] {
        assert_eq!(node.revision.block_id(), threads.revision.block_id());
        assert_eq!(node.events(), threads.events());
    }
}

/// What the end-of-block call costs a chain on which nothing happens:
/// blocks of no transaction, with no root service, with one whose
/// `endBlock` only reads, writes and reports, and with one that first
/// does integer work of about the size of ten SHA-256 compressions
/// (20,000 turns of a loop; no index service has a hash function to call).
/// `cargo test -r -p psinode-native --test index_threads
/// measure_the_end_of_a_block -- --ignored --nocapture`
#[test]
#[ignore]
fn measure_the_end_of_a_block() {
    const BLOCKS: u32 = 500;
    let row = psibase::IndexConfigRow {
        eventRootService: account("idxtree"),
        ..Default::default()
    };
    for (name, mode, turns, named) in [
        (
            "threads, no root service          ",
            Mode::Threads,
            0,
            false,
        ),
        ("threads, endBlock                 ", Mode::Threads, 0, true),
        (
            "threads, endBlock and 20,000 turns",
            Mode::Threads,
            20_000,
            true,
        ),
        ("inline,  no root service          ", Mode::Inline, 0, false),
        ("inline,  endBlock                 ", Mode::Inline, 0, true),
        (
            "inline,  endBlock and 20,000 turns",
            Mode::Inline,
            20_000,
            true,
        ),
    ] {
        let mut node = Node::new("end-cost", mode);
        node.produce_genesis(Load::Tree(0, turns));
        if named {
            node.produce_setting(&row, 0);
        }
        for _ in 0..20 {
            node.produce(0);
        }
        let before = node.threads().stats();
        let began = std::time::Instant::now();
        for _ in 0..BLOCKS {
            node.produce(0);
        }
        let elapsed = began.elapsed();
        let stats = node.threads().stats();
        let blocks = f64::from(BLOCKS);
        println!(
            "{name}: {:7.1} us a block; join {:6.1} us; endBlock {:6.1} us ({} calls)",
            elapsed.as_secs_f64() * 1e6 / blocks,
            (stats.join_ns - before.join_ns) as f64 / 1e3 / blocks,
            (stats.end_block_ns - before.end_block_ns) as f64 / 1e3 / blocks,
            stats.end_blocks - before.end_blocks,
        );
    }
}

/// `endBlock` fails (here a trap when the service has counted 4 events):
/// what it wrote is undone, and the header's root is the last one the
/// service reported in the block before it, or zero if it reported none.
/// On every node alike.
#[test]
fn an_end_of_block_that_fails_leaves_the_root_as_it_was() {
    let mut node = Node::new("tree-trap", Mode::Threads);
    let mut inline = Node::new("tree-trap-inline", Mode::Inline);
    let mut follower = Node::new("tree-trap-follower", Mode::Threads);
    let load = Load::Tree(4, 0);
    let (genesis_block, _) = node.produce_genesis(load);
    inline.produce_genesis(load);
    follower.apply(&genesis_block).unwrap();
    let row = psibase::IndexConfigRow {
        eventRootService: account("idxtree"),
        ..Default::default()
    };
    let (block, id) = node.produce_setting(&row, 0);
    assert_eq!(inline.produce_setting(&row, 0).1, id);
    assert_eq!(
        follower.apply_setting(&block, Some(row.clone())).unwrap(),
        id
    );
    let root_of = |count: u32, ends: u32| {
        let mut root = [0u8; 32];
        root[..4].copy_from_slice(&count.to_le_bytes());
        root[4..8].copy_from_slice(&ends.to_le_bytes());
        root
    };
    for (transactions, root, ended) in [
        // 3 events: ended
        (3, root_of(3, 1), 1),
        // the 4th event reports (4, 1); the end of the block fails
        (1, root_of(4, 1), 1),
        // no event, and the end fails again: no root in this block
        (0, [0u8; 32], 1),
        // the 5th event: ended
        (1, root_of(5, 2), 2),
    ] {
        let (block, id) = node.produce(transactions);
        assert_eq!(
            block.header.eventMerkleRoot, root,
            "{transactions} transactions"
        );
        let ends = scoped(&node.rows(DbId::Events1))
            .get(&b"b"[..])
            .map(|b| u32::from_le_bytes(b[..].try_into().unwrap()));
        assert_eq!(ends, Some(ended));
        assert_eq!(inline.produce(transactions).1, id);
        assert_eq!(follower.apply(&block).unwrap(), id);
    }
    assert_eq!(follower.events(), node.events());
    assert_eq!(inline.events(), node.events());
}

/// The owner, 2026-12-09: "each indexer does not get to know what thread
/// it is on, it just sees the 'standard database' mapped like other
/// services, only native knows that it mapped a different dedicated db".
///
/// A service without a flag, which reaches its rows through the handle
/// every service starts with, is an index service as it stands: its rows
/// are in its thread's `events` database under its account, and nothing
/// is in the `service` database. No service on an index thread opens a
/// database by its number, with the privileged flag or without.
/// What a failed event reported is taken back with what it wrote: the
/// header's root is the last one the root service reported in an event of
/// the block that did not fail, and zero if there is none. (The root
/// service is on the thread of the services that cannot fail; when one of
/// its events fails anyway, nothing is marked and the block goes on.) The
/// same on a node that works on the chain thread and on one that follows.
#[test]
fn a_failed_event_leaves_the_root_as_it_was() {
    let root_of = |count: u32| {
        let mut root = [0u8; 32];
        root[..4].copy_from_slice(&count.to_le_bytes());
        root
    };
    // (how many-th event of an instance fails; for each block its
    // transactions, the root in its header and the count stored after it)
    for (fails_at, blocks) in [
        // The second event of every instance fails
        (
            2,
            vec![
                // 1 is stored and reported; the next reports 2 and fails;
                // a new instance: 2 is stored and reported; the next
                // reports 3 and fails
                (4, root_of(2), Some(2)),
                // one event: it reports 3
                (1, root_of(3), Some(3)),
                // 4 is reported, then 5 by the event that fails
                (2, root_of(4), Some(4)),
                // no event: nothing was reported in this block
                (0, [0u8; 32], Some(4)),
            ],
        ),
        // Every event fails: none of what they report stands
        (1, vec![(3, [0u8; 32], None), (1, [0u8; 32], None)]),
    ] {
        let mut node = Node::new("root-failed", Mode::Threads);
        let mut inline = Node::new("root-failed-inline", Mode::Inline);
        let mut follower = Node::new("root-failed-follower", Mode::Threads);
        let load = Load::Rooting(fails_at);
        let (genesis_block, _) = node.produce_genesis(load);
        inline.produce_genesis(load);
        follower.apply(&genesis_block).unwrap();
        let row = psibase::IndexConfigRow {
            eventRootService: account("idxtree"),
            ..Default::default()
        };
        let (block, id) = node.produce_setting(&row, 0);
        assert_eq!(inline.produce_setting(&row, 0).1, id);
        assert_eq!(
            follower.apply_setting(&block, Some(row.clone())).unwrap(),
            id
        );
        for (transactions, root, stored) in blocks {
            let (block, id) = node.produce(transactions);
            assert_eq!(
                block.header.eventMerkleRoot, root,
                "{fails_at}: {transactions} transactions"
            );
            // Nothing is marked for a service that cannot fail, and it
            // has no row in the table of failed events
            assert_eq!(record_of(&block), None);
            assert!(failed_events(&node.rows(DbId::Events1)).is_empty());
            let count = scoped(&node.rows(DbId::Events1))
                .get(&b"n"[..])
                .map(|n| u32::from_le_bytes(n[..].try_into().unwrap()));
            assert_eq!(count, stored);
            assert_eq!(inline.produce(transactions).1, id);
            assert_eq!(follower.apply(&block).unwrap(), id);
        }
        assert_eq!(follower.events(), node.events());
        assert_eq!(inline.events(), node.events());
    }
}

#[test]
fn an_ordinary_service_is_an_index_service_with_its_standard_database() {
    let mut node = Node::new("own", Mode::Threads);
    let mut follower = Node::new("own-follower", Mode::Inline);
    let (genesis_block, _) = node.produce_genesis(Load::Open);
    follower.apply(&genesis_block).unwrap();
    let (block, id) = node.produce(2);
    // Of a transaction's two requests the first is indexed (`idxown`)
    // and the second fails (`idxnum`)
    assert_eq!(record_of(&block).unwrap(), (4, vec![1, 3]));
    let events3 = node.rows(DbId::Events3);
    assert_eq!(
        failed_events(&events3)
            .iter()
            .map(|row| row.2)
            .collect::<Vec<_>>(),
        ["idxnum", "idxnum"].map(account)
    );
    // `idxown`'s rows: its count and its two events, under its account,
    // in the database of the thread its requests named
    let own = rows_of(&events3, "idxown");
    assert_eq!(own.len(), 3);
    assert_eq!(stored(&events3).len(), 2);
    assert_eq!(events3.len(), 3 + 2);
    assert!(events3.contains_key(&key_of("idxown", b"n")));
    // Nothing of it is in the `service` database, or in another thread's
    assert!(node
        .rows(DbId::Service)
        .keys()
        .all(|key| !key.starts_with(&psio::to_key(&account("idxown")))));
    assert!(node.rows(DbId::Events2).is_empty() && node.rows(DbId::Events1).is_empty());
    assert_eq!(follower.apply(&block).unwrap(), id);
    assert_eq!(follower.events(), node.events());
}

/// A service built with the Rust service library (`rust/test_indexer`:
/// `#[psibase::service]`, two tables, nothing of index threads in it) is
/// an index service as it is. Its tables are in the database of the thread
/// its requests name, under its account, and nothing of it is in the
/// `service` database. Ignored because this workspace does not build wasm
/// services:
///
///     (in rust/test_indexer) cargo psibase build
///     PSINODE_TEST_INDEXER_WASM=<target>/wasm32-wasip1/release/test-indexer.wasm \
///         cargo test -p psinode-native --test index_threads library -- --ignored
#[test]
#[ignore]
fn a_service_built_with_the_library_is_an_index_service() {
    let mut node = Node::new("library", Mode::Threads);
    let mut follower = Node::new("library-follower", Mode::Inline);
    let (genesis_block, _) = node.produce_genesis(Load::Library);
    follower.apply(&genesis_block).unwrap();
    let (first, first_id) = node.produce(3);
    let (second, second_id) = node.produce(2);
    // Of a transaction's four requests the first is the library
    // service's; only `idxfail`'s, the third, fails
    assert_eq!(record_of(&first).unwrap(), (12, vec![2, 6, 10]));
    assert_eq!(record_of(&second).unwrap(), (8, vec![2, 6]));
    let events3 = node.rows(DbId::Events3);
    let own = rows_of(&events3, "idxlib");
    // The row of its count and a row for each of its five events: tables
    // 0 and 1 under its account, each by its primary key
    assert_eq!(own.len(), 1 + 5, "{own:?}");
    assert_eq!(events3.len(), own.len() + failed_events(&events3).len());
    // (`rows_of` gives the keys without the account)
    let table = |index: u16| psio::to_key(&(index, 0u8));
    let counts: Vec<_> = own
        .iter()
        .filter(|(key, _)| key.starts_with(&table(0)))
        .collect();
    assert_eq!(counts.len(), 1);
    // (`CountRow { id, count }`, two fixed members of 4 bytes)
    assert_eq!(counts[0].1[counts[0].1.len() - 4..], 5u32.to_le_bytes());
    assert_eq!(
        own.keys().filter(|key| key.starts_with(&table(1))).count(),
        5
    );
    assert!(node
        .rows(DbId::Service)
        .keys()
        .all(|key| !key.starts_with(&psio::to_key(&account("idxlib")))));
    assert_eq!(follower.apply(&first).unwrap(), first_id);
    assert_eq!(follower.apply(&second).unwrap(), second_id);
    assert_eq!(follower.events(), node.events());
}

/// From outside an index thread an `events` database is opened by its
/// number, 16 and the thread (the owner: "mapped to fixed indexes that can
/// be opened by thread number"), and read as the block before left it. A
/// service without a flag reads the rows of the account beside its own
/// there, as it reads them in the `service` database; nothing writes
/// there. (The opener is a stand-in for the `db` service with `Db::open`'s
/// rule for a read; the real one does not open these databases yet.)
#[test]
fn a_service_without_a_flag_reads_its_index_from_outside() {
    let mut node = Node::new("outside", Mode::Threads);
    let mut follower = Node::new("outside-follower", Mode::Inline);
    let (genesis_block, _) = node.produce_genesis(Load::Outside(false));
    follower.apply(&genesis_block).unwrap();
    let (first, first_id) = node.produce(2);
    let (second, second_id) = node.produce(1);
    // What the reader saw of `idxown`'s count: nothing in the first
    // block (for both transactions), then the 2 that block left
    let seen: Vec<Vec<u8>> = stored(&node.rows(DbId::Events2))
        .into_iter()
        .map(|given| given.2.unwrap())
        .collect();
    assert_eq!(
        seen,
        [
            u32::MAX.to_le_bytes().to_vec(),
            u32::MAX.to_le_bytes().to_vec(),
            2u32.to_le_bytes().to_vec()
        ]
    );
    assert_eq!(follower.apply(&first).unwrap(), first_id);
    assert_eq!(follower.apply(&second).unwrap(), second_id);

    // To write is refused, by the node
    let mut writer = Node::new("outside-write", Mode::Threads);
    writer.produce_genesis(Load::Outside(true));
    let bc = writer.begin();
    let (_, result) = bc.push_transaction(transaction(1), true, true);
    let error = result.unwrap_err().to_string();
    assert!(
        error.contains("an events database is written by its index thread only"),
        "{error}"
    );
}

/// The state checksum producers sign, and a snapshot sent to another
/// node, cover the `events` databases of index threads 1 to 3 (the owner,
/// 2026-12-09: "Add the events databases to the signed state checksum,
/// yes"): no member for them while they are empty; then the root of each;
/// the same on a node that worked on threads and one that worked on the
/// chain thread. Both cover every row the state holds: an erased row of
/// the table of failed events is state until a block removes it.
#[test]
fn the_state_checksum_and_a_snapshot_cover_the_events_databases() {
    use psinode_native::fork_db::{build_state_checksum, hash_database, SnapshotSender};
    let mut node = Node::new("checksum", Mode::Threads);
    let mut inline = Node::new("checksum-inline", Mode::Inline);
    node.produce_genesis(Load::Standard);
    inline.produce_genesis(Load::Standard);
    let checksum =
        |node: &Node| build_state_checksum(&node.system_context, &node.revision).unwrap();
    // Nothing was indexed: the checksum is the two roots, as before
    let before = checksum(&node);
    assert_eq!(before.eventsRoots, None);
    assert_eq!(psio::to_pssz(&before).len(), 65);

    // (at a time that has two hours before it: a block's time is a whole
    // number of seconds from 0, and the chain's first blocks are at its
    // first seconds)
    let at = psibase::block_time_from_seconds(1_700_000_000).unwrap();
    for node in [&mut node, &mut inline] {
        let transactions = (0..3)
            .map(|_| {
                node.next += 1;
                transaction(node.next)
            })
            .collect();
        node.produce_at(at, transactions);
    }
    let with = checksum(&node);
    assert_eq!(with, checksum(&inline));
    let root = |node: &Node, db: DbId| {
        let database = Database::new(node.shared.clone(), node.revision.clone());
        let _session = database.start_read().unwrap();
        hash_database(&database, db).unwrap()
    };
    let roots = with.eventsRoots.clone().expect("the roots");
    assert_eq!(
        [roots.events1, roots.events2, roots.events3],
        [DbId::Events1, DbId::Events2, DbId::Events3].map(|db| root(&node, db))
    );
    assert!(with.is_canonical());

    // A row of the table of failed events from two hours before, which
    // no block has removed yet: it is state like any row
    let time = node
        .rows(DbId::Events3)
        .iter()
        .find_map(|(key, value)| {
            key.starts_with(&psio::to_key(&psibase::failed_index_event_prefix()))
                .then(|| {
                    psio::from_pssz::<psibase::FailedIndexEventRow>(value)
                        .unwrap()
                        .blockTime
                })
        })
        .expect("a failed event");
    let old = psibase::FailedIndexEventRow {
        blockNum: 1,
        blockTime: time - psio::time::Duration::<psio::time::Seconds, u32>::from_ticks(2 * 3_600),
        eventNum: 0,
        service: account("idxfail"),
        emitter: psibase::TRANSACTION_SERVICE,
        key: b"f".to_vec(),
        value: None,
        gas: 5,
    };
    let old_key = psio::to_key(&old.key());
    {
        let database = Database::new(node.shared.clone(), node.revision.clone());
        let session = database.start_write(node.writer.clone()).unwrap();
        database
            .kv_put_raw(DbId::Events3, &old_key, &psio::to_pssz(&old))
            .unwrap();
        node.revision = database.get_modified_revision().unwrap();
        drop(session);
    }
    assert!(node.rows(DbId::Events3).contains_key(&old_key), "stored");
    assert_ne!(root(&node, DbId::Events3), roots.events3);
    let with_old = checksum(&node);
    assert_ne!(with_old, with);
    assert_eq!(
        with_old.eventsRoots.clone().unwrap().events3,
        root(&node, DbId::Events3)
    );

    // What is sent to a node that joins: `service`, `native`, then the
    // three, every row
    let mut sender = SnapshotSender::new(&node.system_context, node.revision.clone());
    let mut sent: std::collections::BTreeMap<u32, Map> = Default::default();
    while let Some(part) = sender.next().unwrap() {
        sent.entry(part.db as u32).or_default().extend(part.rows);
    }
    assert_eq!(sent.keys().copied().collect::<Vec<_>>(), [0, 2, 17, 18, 19]);
    for db in [DbId::Events1, DbId::Events2, DbId::Events3] {
        assert_eq!(sent[&(db as u32)], node.rows(db));
    }
    // A node without index requests sends what it sent before
    let mut empty = Node::new("checksum-empty", Mode::Threads);
    empty.produce_genesis(Load::Standard);
    let mut sender = SnapshotSender::new(&empty.system_context, empty.revision.clone());
    let mut dbs = std::collections::BTreeSet::new();
    while let Some(part) = sender.next().unwrap() {
        dbs.insert(part.db as u32);
    }
    assert_eq!(dbs.into_iter().collect::<Vec<_>>(), [0, 2]);
}

#[test]
fn a_block_whose_record_is_not_valid_is_refused() {
    let mut producer = Node::new("record-producer", Mode::Threads);
    let (genesis_block, _) = producer.produce_genesis(Load::Standard);
    let (block, id) = producer.produce(3);
    let follower = |name: &str| {
        let mut node = Node::new(name, Mode::Threads);
        node.apply(&genesis_block).unwrap();
        node
    };
    assert_eq!(follower("record-good").apply(&block).unwrap(), id);

    let with_record = |record: Option<Vec<u8>>| {
        let mut changed = block.clone();
        changed.failedEvents = record;
        changed
    };
    // 12 requests, events 2, 6 and 10 failed: a set bit is a failed
    // event (`00`), `0c 00`, the word, no more
    let good = block.failedEvents.clone().unwrap();
    // (the section, and in no transaction's subjective data)
    assert!(block
        .subjectiveData
        .iter()
        .flatten()
        .all(|item| *item != good));
    assert_eq!(good, [0, 12, 0, 0b11, 0b0100_0100, 0b0100]);

    // No record: it says that no event failed
    let error = follower("record-none")
        .apply(&with_record(None))
        .unwrap_err();
    assert!(
        error.contains("event 2 of the block is not in its record of failed events"),
        "{error}"
    );
    // The other meaning of the bits than the one with fewer set
    let error = follower("record-turned")
        .apply(&with_record(Some(vec![
            1,
            12,
            0,
            0b11,
            0b1011_1011,
            0b1011,
        ])))
        .unwrap_err();
    assert!(error.contains("is not valid"), "{error}");
    // Another count
    let error = follower("record-count")
        .apply(&with_record(Some(vec![
            0,
            11,
            0,
            0b11,
            0b0100_0100,
            0b0100,
        ])))
        .unwrap_err();
    assert!(
        error.contains("does not match its index requests"),
        "{error}"
    );
    // Not the one form (a zero byte written out)
    let error = follower("record-form")
        .apply(&with_record(Some(vec![
            0,
            12,
            0,
            0b111,
            0b0100_0100,
            0b0100,
            0,
        ])))
        .unwrap_err();
    assert!(error.contains("is not valid"), "{error}");
    // An event of the service that cannot fail (event 3) marked
    let error = follower("record-cannot-fail")
        .apply(&with_record(Some(vec![
            0,
            12,
            0,
            0b11,
            0b0100_1100,
            0b0100,
        ])))
        .unwrap_err();
    assert!(error.contains("cannot fail"), "{error}");
    // An event that fails here and that the record does not mark (event
    // 2, `idxfail`'s): the node cannot have the index the block's producer
    // says it has
    let error = follower("record-unmarked")
        .apply(&with_record(Some(vec![
            0,
            12,
            0,
            0b11,
            0b0100_0000,
            0b0100,
        ])))
        .unwrap_err();
    assert!(
        error.contains("event 2 of the block is not in its record of failed events and failed in index service idxfail here"),
        "{error}"
    );
    // An event marked that does not fail (event 0): a producer cannot
    // fail an event by its own word
    let error = follower("record-marked")
        .apply(&with_record(Some(vec![
            0,
            12,
            0,
            0b11,
            0b0100_0101,
            0b0100,
        ])))
        .unwrap_err();
    assert!(
        error.contains("the block's record of failed events marks event 0 and index service idxa indexed it here"),
        "{error}"
    );

    // A record on a block without index requests
    let (genesis_one, _) = {
        let mut node = Node::new("record-empty-producer", Mode::None);
        node.produce_genesis(Load::Standard)
    };
    let mut changed = genesis_one.clone();
    changed.failedEvents = Some(vec![1, 1, 0, 0, 0]);
    let error = Node::new("record-empty", Mode::Threads)
        .apply(&changed)
        .unwrap_err();
    assert!(
        error.contains("does not match its index requests"),
        "{error}"
    );
}

#[test]
fn a_block_given_up_leaves_nothing_and_forks_have_their_own_events() {
    let mut node = Node::new("forks", Mode::Threads);
    node.produce_genesis(Load::Standard);
    node.produce(4);
    let parent = node.revision.clone();
    let before = node.events();
    assert_eq!(stored(&before[0]).len(), 4);

    // A block that is given up while its index threads are at work, and a
    // transaction that is executed and not committed
    let bc = node.begin();
    for n in 0..6 {
        let (_, result) = bc.push_transaction(transaction(1000 + n), true, true);
        result.unwrap();
    }
    let (_, result) = bc.exec(&Rc::new(transaction(2000)), None, true, false);
    result.unwrap();
    assert_eq!(bc.index_event_count.get(), 24);
    drop(bc);
    assert_eq!(node.events(), before);

    // Two blocks on one parent: each has the parent's events and its own
    let (_, id_a) = node.produce(2);
    let fork_a = node.revision.clone();
    node.revision = parent.clone();
    let (_, id_b) = node.produce(5);
    let fork_b = node.revision.clone();
    assert_ne!(id_a, id_b);
    assert_eq!(stored(&node.rows_at(&fork_a, DbId::Events3)).len(), 6);
    assert_eq!(stored(&node.rows_at(&fork_b, DbId::Events3)).len(), 9);
    assert_eq!(node.rows_at(&parent, DbId::Events3), before[0]);
    // A block on fork A reads fork A's events (the value `idxb` is given)
    node.revision = fork_a;
    node.produce(1);
    let seen = stored(&node.rows(DbId::Events2))
        .last()
        .unwrap()
        .2
        .clone()
        .unwrap();
    assert_eq!(seen, 6u32.to_le_bytes());
    // The stored entries are what a node reads after a restart: the same
    // parts under each block's id
    let reread = node
        .shared
        .get_revision(&node.writer, &id_b)
        .unwrap()
        .unwrap();
    assert_eq!(stored(&node.rows_at(&reread, DbId::Events3)).len(), 9);
}

/// An event that never ends is ended by its gas, on every node alike and
/// with no clock: the node that produces, one that does the work on the
/// chain thread and one that follows count the same gas and store the same.
#[test]
fn an_event_out_of_gas_fails_the_same_on_every_node() {
    let mut producer = Node::new("slow-producer", Mode::Threads);
    let mut inline = Node::new("slow-inline", Mode::Inline);
    let mut follower = Node::new("slow-follower", Mode::Threads);
    let (genesis_block, _) = producer.produce_genesis(Load::WithSlow);
    inline.produce_genesis(Load::WithSlow);
    follower.apply(&genesis_block).unwrap();
    let (block, id) = producer.produce(2);
    // Each of the two events to `idxslow` used its 20,000,000 of gas
    let (count, failed) = record_of(&block).unwrap();
    assert_eq!(count, 10);
    assert_eq!(failed, [2, 4, 7, 9]);
    assert_eq!(inline.produce(2).1, id);
    // The follower runs them too, to the same end
    assert_eq!(follower.apply(&block).unwrap(), id);
    let used = producer.threads().stats().gas_used;
    assert!(used > 40_000_000 && used < 41_000_000, "{used}");
    assert_eq!(inline.threads().stats().gas_used, used);
    assert_eq!(follower.threads().stats().gas_used, used);
    assert_eq!(follower.events(), producer.events());
    assert_eq!(inline.events(), producer.events());
    // What `idxslow` wrote before it ran out of time is gone, and each of
    // its events is in the table of failed events of its database
    let events2 = follower.rows(DbId::Events2);
    assert!(!events2.contains_key(&b"y"[..]));
    assert_eq!(
        failed_events(&events2),
        [(3, 4, account("idxslow")), (3, 9, account("idxslow"))]
    );
    assert_eq!(
        failed_events(&follower.rows(DbId::Events3)),
        [(3, 2, account("idxfail")), (3, 7, account("idxfail"))]
    );
}

/// What the host does for an index service is paid in the event's gas
/// (`index_gas`): an event whose gas covers its own operators and not its
/// first database call fails there, on every node.
#[test]
fn a_host_call_is_paid_in_gas() {
    use psinode_native::index_gas::DATABASE_CALL;
    let run = |name: &str, gas: u64| {
        let mut producer = Node::new(&format!("{name}-producer"), Mode::Threads);
        let mut inline = Node::new(&format!("{name}-inline"), Mode::Inline);
        let mut follower = Node::new(&format!("{name}-follower"), Mode::Threads);
        let load = Load::Requests(1, 3, "idxa", gas);
        let (genesis_block, _) = producer.produce_genesis(load);
        inline.produce_genesis(load);
        follower.apply(&genesis_block).unwrap();
        let (block, id) = producer.produce(1);
        assert_eq!(inline.produce(1).1, id);
        assert_eq!(follower.apply(&block).unwrap(), id);
        let used = producer.threads().stats().gas_used;
        assert_eq!(inline.threads().stats().gas_used, used);
        assert_eq!(follower.threads().stats().gas_used, used);
        (record_of(&block), used)
    };
    // `idxa` reads a row and writes two, through the handle it starts
    // with. Less than one database call: it fails at the first, with all
    // its gas gone.
    assert_eq!(
        run("gas-short", DATABASE_CALL - 1),
        (Some((1, vec![0])), DATABASE_CALL - 1)
    );
    // Enough: what it used is mostly what the host took, for its three
    // database calls
    let (record, used) = run("gas-enough", 1_000_000);
    assert_eq!(record, None);
    assert!(
        used > 3 * DATABASE_CALL && used < 4 * DATABASE_CALL,
        "{used}"
    );
}

/// A failure that is the node's and not the event's (here: the engine
/// fails under the event) marks nothing and writes nothing: the node does
/// not produce the block, and a node that follows does not take it. The
/// event's own outcome is still every node's.
#[test]
fn a_failure_of_the_node_is_not_the_events() {
    use psinode_native::error::Error;
    use psinode_native::index_threads::is_node_failure;
    assert!(is_node_failure(&Error::Engine(String::new())));
    assert!(is_node_failure(&Error::StorageFull(String::new())));
    assert!(is_node_failure(&Error::Storage(String::new())));
    // Every error of the storage layer itself is the node's; a refusal
    // of what was asked is the caller's
    use psinode_native::db::Error as DbError;
    let io = || std::io::Error::other("input/output error");
    for storage in [
        psinode_storage::Error::Io("data file".into(), io()),
        psinode_storage::Error::Runtime("database is closed".into()),
        psinode_storage::Error::Cancelled(psinode_storage::accounting::Cancelled("budget".into())),
    ] {
        assert!(is_node_failure(&Error::from(DbError::Storage(storage))));
    }
    assert!(!is_node_failure(&Error::from(DbError::Message(
        "the table of failed events is written by the node only".into()
    ))));
    assert!(is_node_failure(&Error::Timeout));
    assert!(is_node_failure(&Error::Deferred(String::new())));
    assert!(!is_node_failure(&Error::msg("a trap, an abort, a refusal")));
    // What the engine reports that is no outcome of the code
    use psizam::engine::CallError;
    assert!(is_node_failure(&CallError::Engine("x".into()).into()));
    assert!(is_node_failure(
        &CallError::Instantiation("x".into()).into()
    ));
    assert!(!is_node_failure(&CallError::NoExport("x".into()).into()));

    for mode in [Mode::Threads, Mode::Inline] {
        let mut producer = Node::new("node-failure", mode);
        let mut follower = Node::new("node-failure-follower", mode);
        let (genesis_block, _) = producer.produce_genesis(Load::Standard);
        follower.apply(&genesis_block).unwrap();
        let before = producer.events();
        // Event 1 (`idxb`'s) is one that succeeds
        producer.threads().engine_fails_at.set(Some(1));
        let bc = producer.begin();
        let (trace, result) = bc.push_transaction(transaction(1), true, true);
        result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
        let error = bc
            .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
            .map(|_| ())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("index thread 2 could not run") && error.contains("the engine failed"),
            "{error}"
        );
        drop(bc);
        assert_eq!(producer.events(), before);
        // Without it the block is produced, and a node whose engine
        // fails under it does not take it and marks nothing
        producer.threads().engine_fails_at.set(None);
        let (block, id) = producer.produce(1);
        follower.threads().engine_fails_at.set(Some(1));
        let error = follower.apply(&block).unwrap_err();
        assert!(error.contains("index thread 2 could not run"), "{error}");
        // and takes it when the cause is gone
        follower.threads().engine_fails_at.set(None);
        assert_eq!(follower.apply(&block).unwrap(), id);
        assert_eq!(follower.events(), producer.events());

        // The same when the store fails under a write of an event (an
        // I/O error inside `kvPut`): the node's failure, not the
        // event's. A producer does not produce the block; a node that
        // follows does not take a good block, marks nothing, and takes
        // it when its store works again.
        let before = producer.events();
        producer.threads().storage_fails_at.set(Some(1));
        let bc = producer.begin();
        let (trace, result) = bc.push_transaction(transaction(2), true, true);
        result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
        let error = bc
            .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
            .map(|_| ())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("index thread 2 could not run") && error.contains("the store failed"),
            "{error}"
        );
        drop(bc);
        assert_eq!(producer.events(), before);
        producer.threads().storage_fails_at.set(None);
        let (block, id) = producer.produce(1);
        // (the block's own failed event is marked; the one the store
        // failed under is not)
        assert_eq!(record_of(&block).unwrap().1, [2]);
        follower.threads().storage_fails_at.set(Some(1));
        let error = follower.apply(&block).unwrap_err();
        assert!(
            error.contains("index thread 2 could not run") && error.contains("the store failed"),
            "{error}"
        );
        follower.threads().storage_fails_at.set(None);
        assert_eq!(follower.apply(&block).unwrap(), id);
        assert_eq!(follower.events(), producer.events());
    }
}

/// What an index thread's own failure is when it reaches the chain thread
/// (gofractally/psibase#2500): it keeps its kind. The fork database tells
/// the kinds apart by the error's type, not by its text: no room, another
/// error of the store, and everything else of the closed list
/// (`fork_db.rs`, `execute_block`). The block is taken when the cause is
/// gone.
#[test]
fn a_threads_failure_keeps_its_kind_through_the_join() {
    use psinode_native::error::Error;
    use psinode_native::index_threads::is_node_failure;
    for mode in [Mode::Threads, Mode::Inline] {
        let mut producer = Node::new("kind", mode);
        let mut follower = Node::new("kind-follower", mode);
        let (genesis_block, _) = producer.produce_genesis(Load::Standard);
        follower.apply(&genesis_block).unwrap();
        let (block, id) = producer.produce(1);
        let before = follower.events();

        // The store has no room under an event's write
        follower.threads().store_full_at.set(Some(1));
        let error = follower.apply_typed(&block).unwrap_err();
        follower.threads().store_full_at.set(None);
        assert!(error.is_storage_full(), "{mode:?}: {error:?}");
        assert!(
            error.to_string().contains("index thread 2 could not run"),
            "{error}"
        );

        // The store fails otherwise (an I/O error)
        follower.threads().storage_fails_at.set(Some(1));
        let error = follower.apply_typed(&block).unwrap_err();
        follower.threads().storage_fails_at.set(None);
        assert!(matches!(error, Error::Storage(_)), "{mode:?}: {error:?}");
        assert!(
            error.to_string().contains("index thread 2 could not run"),
            "{error}"
        );

        // The engine fails under an event
        follower.threads().engine_fails_at.set(Some(1));
        let error = follower.apply_typed(&block).unwrap_err();
        follower.threads().engine_fails_at.set(None);
        assert!(matches!(error, Error::Engine(_)), "{mode:?}: {error:?}");

        // A thread cannot begin the block
        follower.threads().begin_fails.set(true);
        let error = follower.apply_typed(&block).unwrap_err();
        follower.threads().begin_fails.set(false);
        assert!(
            is_node_failure(&error)
                && !error.is_storage_full()
                && !matches!(error, Error::Storage(_)),
            "{mode:?}: {error:?}"
        );
        assert!(error.to_string().contains("could not run"), "{error}");

        // Nothing was marked or written, and the block is taken
        assert_eq!(follower.events(), before);
        assert_eq!(follower.apply_typed(&block).unwrap(), id);
        assert_eq!(follower.events(), producer.events());
    }
}

/// THE TWO HANDLES AN INDEX SERVICE STARTS WITH ARE OF ITS THREAD'S
/// DATABASE (gofractally/psibase#3406, rule 5). A service that calls
/// nobody puts a row through handle 0 in its event: the row is in the
/// thread's `events` database under the service's account, and not in the
/// service database. The same account, called in a transaction, puts
/// through handle 0 too, and that row is in the service database only.
/// Through handle 1 the event reads the row the account beside it wrote on
/// the same thread; a put through handle 1 fails the event.
#[test]
fn an_index_services_starting_handles_are_of_its_threads_database() {
    let mut node = Node::new("starting", Mode::Threads);
    let mut follower = Node::new("starting-follower", Mode::Inline);
    let (genesis_block, _) = node.produce_genesis(Load::Starting);
    follower.apply(&genesis_block).unwrap();
    let (block, id) = node.produce(1);
    // Of the three requests the last fails: `idxone` puts through handle 1
    assert_eq!(record_of(&block).unwrap(), (3, vec![2]));
    let events3 = node.rows(DbId::Events3);
    assert_eq!(failed_events(&events3), [(3, 2, account("idxone"))]);
    let sibling = psio::to_key(&beside("idxzero", 1));
    let own = psio::to_key(&account("idxzero"));
    assert_eq!(sibling[..7], own[..7]);
    // The thread's database: the row of the account beside, and the two
    // rows of `idxzero`'s event. What handle 1 read there is that row
    // (1 byte, `s`)
    let read = [&1u64.to_le_bytes()[..], b"s", &[0; 7]].concat();
    let rows: Map = [
        (key_of("idxzero", b"e"), b"e".to_vec()),
        (key_of("idxzero", b"r"), read),
        ([&sibling[..], b"s"].concat(), b"s".to_vec()),
    ]
    .into_iter()
    .collect();
    let indexed: Map = events3
        .iter()
        .filter(|(key, _)| key.starts_with(&own[..7]))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    assert_eq!(indexed, rows);
    assert_eq!(events3.len(), rows.len() + 1);
    assert!(node.rows(DbId::Events2).is_empty() && node.rows(DbId::Events1).is_empty());
    // The service database: the row the transaction's call put, alone
    let service: Map = [(key_of("idxzero", b"t"), b"t".to_vec())]
        .into_iter()
        .collect();
    assert_eq!(node.rows(DbId::Service), service);
    assert_eq!(follower.apply(&block).unwrap(), id);
    assert_eq!(follower.events(), node.events());
    // Why the third failed, as a node says it that is given the block
    // without the mark
    let mut unmarked = block.clone();
    unmarked.failedEvents = None;
    let mut other = Node::new("starting-unmarked", Mode::Threads);
    other.apply(&genesis_block).unwrap();
    let error = other.apply(&unmarked).unwrap_err();
    let family: String = psio::to_key(&account("idxone"))[..7]
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect();
    assert!(
        error.contains(&format!(
            "Cannot write to this db handle db=19 prefix={family} mode=1"
        )),
        "{error}"
    );
}

/// THE TABLE OF FAILED EVENTS IS THE NODE'S, in every `events` database:
/// a service's put or remove under the table's prefix is refused
/// (`check_not_failed_events_table`). No index service reaches the table
/// to write: handle 0 is under its own account, and handle 1 only reads.
/// A transaction does. `events0` is the write-only database, and a
/// service that may open databases opens it by its number and writes it:
/// its put of a key of the table and its remove of that key are refused
/// in the guard's words, and its put of the first key above the table is
/// taken.
#[test]
fn a_service_cannot_write_the_table_of_failed_events() {
    let table = psio::to_key(&psibase::failed_index_event_prefix());
    let mut above = table.clone();
    *above.last_mut().unwrap() = 1;
    let mut node = Node::new("failed-table", Mode::Inline);
    node.produce_genesis(Load::Events0);
    let bc = node.begin();
    // The first key above the table: the put is taken
    let (trace, result) = bc.push_transaction(transaction_of(1, 1000), true, true);
    result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
    // A key of the table: the put is refused, and so is the remove
    for (n, action, what) in [(2, 1600, "put"), (3, 2200, "remove")] {
        let (_, result) = bc.push_transaction(transaction_of(n, action), true, true);
        let error = result
            .expect_err(&format!("the {what} of a key of the table was taken"))
            .to_string();
        assert!(
            error.contains("the table of failed events is written by the node only"),
            "{what}: {error}"
        );
    }
    let (block, _) = node.finish(&bc);
    assert_eq!(block.transactions.len(), 1);
    let rows = node.rows(DbId::WriteOnly);
    assert_eq!(rows.get(&above).map(Vec::as_slice), Some(&b"hello"[..]));
    assert!(!rows.keys().any(|key| key.starts_with(&table)));
}

/// AN INDEX SERVICE IS ALONE WITH ITS DATABASE: EVERY CALL IS REFUSED,
/// WHATEVER IT NAMES (gofractally/psibase#3406, rule 15), and the event
/// that made it fails. `idxcall` calls another index service. `idxopens`
/// makes the call a service's library made for its own tables before
/// every service started with its two handles, `db::open` of its own
/// rows: the node answered that one itself on an index thread, and
/// answers none now.
#[test]
fn an_index_service_cannot_call_another_service() {
    for caller in ["idxcall", "idxopens"] {
        let mut producer = Node::new(&format!("calls-{caller}"), Mode::Threads);
        let (genesis_block, _) = producer.produce_genesis(Load::Calls(caller));
        let (block, id) = producer.produce(1);
        assert_eq!(record_of(&block), Some((1, vec![0])), "{caller}");
        let events3 = producer.rows(DbId::Events3);
        assert_eq!(failed_events(&events3), [(3, 0, account(caller))]);
        assert_eq!(events3.len(), 1, "{caller}");
        let mut follower = Node::new(&format!("calls-{caller}-follower"), Mode::Threads);
        follower.apply(&genesis_block).unwrap();
        assert_eq!(follower.apply(&block).unwrap(), id);
        // Why it failed, as a node says it that is given the block
        // without the mark
        let mut unmarked = block.clone();
        unmarked.failedEvents = None;
        let mut other = Node::new(&format!("calls-{caller}-unmarked"), Mode::Threads);
        other.apply(&genesis_block).unwrap();
        let error = other.apply(&unmarked).unwrap_err();
        assert!(
            error.contains("an index service cannot call another service"),
            "{caller}: {error}"
        );
    }
}

/// One index thread is for the index services that cannot fail. Its events
/// state no gas and are limited by their number: so many a transaction
/// (`IndexConfigRow`, 7 unless the producers set another), so many a block.
#[test]
fn the_thread_of_the_services_that_cannot_fail_takes_only_them_and_so_many() {
    assert_eq!(psibase::IndexConfigRow::CANNOT_FAIL_INDEX_THREAD, 1);
    assert_eq!(
        psibase::IndexConfigRow::default().maxCannotFailEventsPerTransaction,
        7
    );
    // (the owner, 2026-12-09: "1000 is fine. value size of 1024")
    assert_eq!(
        psibase::IndexConfigRow::default().maxCannotFailEventsPerBlock,
        1000
    );
    assert_eq!(psibase::IndexConfigRow::MAX_CANNOT_FAIL_EVENT_VALUE, 1024);
    let second = 1_000_000_000u64;
    let attempt = |name: &str, load: Load| -> Result<(), String> {
        let mut node = Node::new(name, Mode::Threads);
        node.produce_genesis(load);
        let bc = node.begin();
        let (_, result) = bc.push_transaction(transaction(1), true, true);
        result.map_err(|e| e.to_string())
    };
    // Another service is not indexed there, and one that cannot fail is
    // indexed nowhere else
    let error = attempt("class-other", Load::Requests(1, 1, "idxa", 0)).unwrap_err();
    assert!(
        error.contains("only an index service that cannot fail is indexed on the thread"),
        "{error}"
    );
    let error = attempt("class-elsewhere", Load::Requests(1, 3, "idxroot", second)).unwrap_err();
    assert!(
        error.contains("is indexed on the thread of the services that cannot fail only"),
        "{error}"
    );
    // No gas is stated there
    let error = attempt("class-gas", Load::Requests(1, 1, "idxroot", 1)).unwrap_err();
    assert!(error.contains("states no gas"), "{error}");
    // Seven a transaction; the eighth fails it, and says the limit
    // A value of 1,024 bytes and no more; another thread takes more
    attempt("class-value", Load::RootValue(1024)).unwrap();
    let error = attempt("class-value-over", Load::RootValue(1025)).unwrap_err();
    assert!(
        error.contains("index request value exceeds MAX_CANNOT_FAIL_EVENT_VALUE (1024)"),
        "{error}"
    );
    attempt("class-value-other", Load::Fails(1025)).unwrap();
    attempt("class-seven", Load::Requests(7, 1, "idxroot", 0)).unwrap();
    let error = attempt("class-eight", Load::Requests(8, 1, "idxroot", 0)).unwrap_err();
    assert!(
        error.contains("transaction exceeds maxCannotFailEventsPerTransaction (7)"),
        "{error}"
    );

    // The producers set other limits: 3 a transaction, 7 a block. They
    // hold from the next block on.
    let mut producer = Node::new("caps", Mode::Threads);
    let mut follower = Node::new("caps-follower", Mode::Threads);
    let (genesis_block, _) = producer.produce_genesis(Load::Requests(3, 1, "idxroot", 0));
    follower.apply(&genesis_block).unwrap();
    let limits = |per_block: u32, per_transaction: u32| psibase::IndexConfigRow {
        maxCannotFailEventsPerBlock: per_block,
        maxCannotFailEventsPerTransaction: per_transaction,
        ..Default::default()
    };
    let set = |node: &mut Node,
               row: psibase::IndexConfigRow,
               transactions: u32|
     -> Result<(Block, Checksum256), String> {
        let bc = node.begin();
        bc.db
            .kv_put(psibase::IndexConfigRow::DB, &row.key(), &row)
            .unwrap();
        for _ in 0..transactions {
            node.next += 1;
            let (_, result) = bc.push_transaction(transaction(node.next), true, true);
            result.map_err(|e| e.to_string())?;
        }
        Ok(node.finish(&bc))
    };
    // The block that sets 2 a transaction is still held to 7: its
    // transaction of 3 is taken
    let (block, id) = set(&mut producer, limits(7, 2), 1).unwrap();
    assert_eq!(
        follower.apply_setting(&block, Some(limits(7, 2))).unwrap(),
        id
    );
    // The next block is held to 2
    let bc = producer.begin();
    let (_, result) = bc.push_transaction(transaction(100), true, true);
    let error = result.unwrap_err().to_string();
    assert!(
        error.contains("transaction exceeds maxCannotFailEventsPerTransaction (2)"),
        "{error}"
    );
    drop(bc);
    // 3 a transaction and 7 a block, from the block after this one
    let (block, id) = set(&mut producer, limits(7, 3), 0).unwrap();
    assert_eq!(
        follower.apply_setting(&block, Some(limits(7, 3))).unwrap(),
        id
    );

    // A block has room for two such transactions. The node that produces
    // puts the third off: it is not in the block, and it is in the next.
    let bc = producer.begin();
    bc.defer_uncompiled_code.set(true);
    for n in 0..2 {
        let (trace, result) = bc.push_transaction(transaction(200 + n), true, true);
        result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
    }
    let (_, result) = bc.push_transaction(transaction(202), true, true);
    let error = result.unwrap_err();
    assert!(
        matches!(error, psinode_native::error::Error::Deferred(_)),
        "{error}"
    );
    bc.defer_uncompiled_code.set(false);
    let (block, id) = producer.finish(&bc);
    assert_eq!(block.transactions.len(), 2);
    assert_eq!(producer.threads().stats().requests, 3 + 6);
    assert_eq!(follower.apply(&block).unwrap(), id);
    let bc = producer.begin();
    let (trace, result) = bc.push_transaction(transaction(202), true, true);
    result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
    let (block, id) = producer.finish(&bc);
    assert_eq!(follower.apply(&block).unwrap(), id);

    // A block with three such transactions is not valid: a node that
    // follows refuses it. (Made by a producer whose own limit is higher:
    // the same chain, with the row left as it was on this node alone.)
    let mut cheat = Node::new("caps-cheat", Mode::Threads);
    let mut honest = Node::new("caps-honest", Mode::Threads);
    let (genesis_block, _) = cheat.produce_genesis(Load::Requests(3, 1, "idxroot", 0));
    honest.apply(&genesis_block).unwrap();
    let (block, id) = set(&mut cheat, limits(7, 3), 0).unwrap();
    assert_eq!(
        honest.apply_setting(&block, Some(limits(7, 3))).unwrap(),
        id
    );
    let bc = cheat.begin();
    bc.max_cannot_fail_for_test(100, 3);
    for n in 0..3 {
        let (trace, result) = bc.push_transaction(transaction(300 + n), true, true);
        result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
    }
    let (block, _) = cheat.finish(&bc);
    let error = honest.apply(&block).unwrap_err();
    assert!(
        error.contains("block exceeds maxCannotFailEventsPerBlock (7)"),
        "{error}"
    );
}

/// The trial run of a transaction runs its index requests too, on the
/// thread that does the trial, and keeps nothing of what they write. What
/// each used is remembered: the same request in a block is compared with
/// it, in the record the node keeps of each index service.
#[test]
fn a_trial_run_measures_index_requests_and_keeps_nothing() {
    let mut node = Node::new("trial", Mode::Threads);
    node.produce_genesis(Load::Standard);
    let before = node.events();

    // The trial: a block that is never closed, whose index requests go to
    // no index thread
    let bc = BlockContext::new(
        &node.system_context,
        node.revision.clone(),
        node.writer.clone(),
        true,
    )
    .unwrap();
    bc.start(None, AccountNumber::default(), 0, 0).unwrap();
    *bc.trial_index.borrow_mut() = Some(Vec::new());
    let (trace, result) = bc.push_transaction(transaction(1), true, true);
    result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
    let samples = bc.run_trial_index().unwrap();
    drop(bc);
    let by = |name: &str| {
        *samples
            .iter()
            .find(|sample| sample.service == account(name))
            .unwrap()
    };
    assert_eq!(samples.len(), 4);
    assert!(!by("idxa").failed && by("idxa").gas_used > 0 && by("idxa").ns > 0);
    assert!(by("idxfail").failed);
    // (the thread of the services that cannot fail counts no gas)
    assert_eq!((by("idxroot").thread, by("idxroot").gas_used), (1, 0));
    assert_eq!(by("idxb").thread, 2);
    // Nothing was stored, and no record of the services was made
    assert_eq!(node.events(), before);
    assert!(node.threads().reputation().is_empty());
    let threads = node.threads();
    assert_eq!(
        threads.estimates.get(by("idxa").key).unwrap().gas_used,
        by("idxa").gas_used
    );

    // The same transaction in a block: the same requests, the same gas
    node.produce(1);
    let reputation = threads.reputation();
    let a = reputation[&account("idxa")];
    assert_eq!(
        (a.events, a.failed, a.gas_used),
        (1, 0, by("idxa").gas_used)
    );
    assert_eq!(a.gas_ratio(), Some((1.0, 0.0)));
    assert!(a.ns_per_gas().unwrap() > 0.0);
    assert_eq!(reputation[&account("idxfail")].failed, 1);
    // A request that had no trial run is not compared: `idxb`'s value is
    // what its transaction read, which is another in the next block
    assert_eq!(reputation[&account("idxb")].compared, 1);
    node.produce(1);
    assert_eq!(threads.reputation()[&account("idxa")].compared, 2);
    assert_eq!(threads.reputation()[&account("idxb")].compared, 1);
    assert_eq!(threads.reputation()[&account("idxb")].events, 2);
}

/// A thread that tries transactions (a worker of the run queue) does their
/// trial runs with the node's memory of them, while the node's index
/// threads work on an open block with the same `events` databases. The
/// trial waits for no index thread, and nothing of it is in the block: a
/// node where no trial ever ran makes the same block.
#[test]
fn a_trial_run_beside_an_open_block_neither_waits_nor_is_seen() {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    const COUNT: u32 = 30;
    let mut node = Node::new("beside", Mode::Threads);
    let mut alone = Node::new("beside-alone", Mode::Threads);
    let mut follower = Node::new("beside-follower", Mode::Inline);
    let (genesis, _) = node.produce_genesis(Load::WithSlow);
    alone.produce_genesis(Load::WithSlow);
    follower.apply(&genesis).unwrap();

    let trials = Arc::new(AtomicU32::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let worker = {
        let handle = node
            .threads()
            .trial_indexing()
            .expect("index threads that are threads");
        let database = node.shared.share();
        // (the state the open block is built on)
        let revision = node.revision.clone();
        let (trials, stop) = (trials.clone(), stop.clone());
        std::thread::spawn(move || {
            let system_context = Rc::new(SystemContext::new(
                database.attach().unwrap(),
                WasmCache::new(16, None).unwrap(),
            ));
            *system_context.index_threads.borrow_mut() =
                Some(Rc::new(IndexThreads::for_trials(handle)));
            let writer = system_context.shared_database.create_writer();
            let mut n = 0;
            let mut threads_seen = std::collections::BTreeSet::new();
            while !stop.load(Ordering::Acquire) {
                n = n % COUNT + 1;
                let bc = BlockContext::new(&system_context, revision.clone(), writer.clone(), true)
                    .unwrap();
                // (as a block would be begun: were index work begun from
                // this thread, its requests would go to index threads)
                bc.keep_ui_events.set(true);
                bc.start(None, AccountNumber::default(), 0, 0).unwrap();
                assert!(
                    bc.index_progress(2).is_none(),
                    "a thread that tries transactions has no index threads"
                );
                *bc.trial_index.borrow_mut() = Some(Vec::new());
                let (trace, result) = bc.push_transaction(transaction(n), true, true);
                result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
                let samples = bc.run_trial_index().unwrap();
                assert_eq!(samples.len(), 5);
                threads_seen.extend(samples.iter().map(|sample| sample.thread));
                trials.fetch_add(1, Ordering::AcqRel);
            }
            threads_seen
        })
    };

    let bc = node.begin();
    for n in 1..=COUNT {
        let (trace, result) = bc.push_transaction(transaction(n), true, true);
        result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
    }
    // Two trials that began after the block's last transaction end while
    // thread 2 still has the block's slow events to do
    let seen = trials.load(Ordering::Acquire);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while trials.load(Ordering::Acquire) < seen + 3 {
        assert!(std::time::Instant::now() < deadline, "the trial runs wait");
        std::thread::yield_now();
    }
    let done = bc.index_progress(2).unwrap();
    let (block, id) = node.finish(&bc);
    node.next = COUNT;
    stop.store(true, Ordering::Release);
    let threads_seen = worker.join().unwrap();
    assert_eq!(threads_seen.into_iter().collect::<Vec<_>>(), [1, 2, 3]);
    let count = record_of(&block).unwrap().0;
    assert_eq!(count, COUNT * 5);
    assert!(
        done < count - 5,
        "thread 2 had finished ({done} of {count}) before three trial runs had"
    );

    // The block is the block of a node where no trial ran, and its
    // `events` databases are the same
    assert_eq!(alone.produce(COUNT).1, id);
    assert_eq!(alone.events(), node.events());
    assert_eq!(follower.apply(&block).unwrap(), id);
    assert_eq!(follower.events(), node.events());
    // The node remembers the trials of the other thread, and its record
    // of the services compares the block with them
    assert!(!node.threads().estimates.is_empty());
    assert!(node.threads().reputation()[&account("idxslow")].compared > 0);
    assert!(alone.threads().estimates.is_empty());
    // What the node shows
    let perf = node.threads().perf_json();
    assert!(
        perf.contains("\"service\":\"idxslow\"") && perf.contains("\"gasRatio\":1.000"),
        "{perf}"
    );
}

/// The node that produces a block puts off a transaction from its queue
/// when an index thread cannot be expected to finish the transaction's
/// requests before the block must be closed. It is the node's own
/// judgement: nothing is recorded, and a node that follows applies
/// whatever the block holds.
#[test]
fn a_producer_puts_off_what_an_index_thread_has_no_time_for() {
    use psinode_native::index_threads::{IndexRequest, DEFAULT_NS_PER_GAS};
    use std::time::{Duration, Instant};
    const GAS: u64 = 20_000_000;
    let mut producer = Node::new("budget", Mode::Threads);
    let mut follower = Node::new("budget-follower", Mode::Threads);
    let (genesis_block, _) = producer.produce_genesis(Load::Requests(1, 2, "idxslow", GAS));
    follower.apply(&genesis_block).unwrap();
    let threads = producer.threads();
    threads.reserve.set(Duration::from_millis(10));
    let request = IndexRequest {
        event_num: 0,
        trx_num: 0,
        emitter: psibase::TRANSACTION_SERVICE,
        service: account("idxslow"),
        gas: GAS,
        key: b"k1".to_vec(),
        value: Some(b"hello".to_vec()),
    };
    // Nothing is known of the service: its stated gas at the dearest rate
    let ceiling = (GAS as f64 * DEFAULT_NS_PER_GAS) as u64;
    assert_eq!(threads.estimate_ns(&request), ceiling);

    // Time for it: taken. The time allowed is the thread's backlog until
    // the thread has done the work, and then it is given back.
    let bc = producer.begin();
    bc.set_index_deadline(Instant::now() + Duration::from_secs(600));
    bc.defer_uncompiled_code.set(true);
    let (trace, result) = bc.push_transaction(transaction(1), true, true);
    result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
    let waiting = Instant::now() + Duration::from_secs(60);
    while bc.index_backlog_ns(2).unwrap() != 0 {
        assert!(
            Instant::now() < waiting,
            "the thread's backlog was not given back"
        );
        std::thread::yield_now();
    }
    // No time for it (the block must be closed within the reserve): put
    // off, and not in the block
    bc.set_index_deadline(Instant::now() + Duration::from_millis(5));
    let (_, result) = bc.push_transaction(transaction(2), true, true);
    assert!(matches!(
        result.unwrap_err(),
        psinode_native::error::Error::Deferred(_)
    ));
    assert_eq!(threads.postponed.get(), 1);
    assert_eq!(bc.index_backlog_ns(2), Some(0));
    // Not from the queue (a node's own transaction, a block applied):
    // never put off
    bc.defer_uncompiled_code.set(false);
    let (trace, result) = bc.push_transaction(transaction(3), true, true);
    result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
    let (block, id) = producer.finish(&bc);
    assert_eq!(block.transactions.len(), 2);
    assert_eq!(follower.apply(&block).unwrap(), id);
    // The transaction that was put off is taken in the next block
    let bc = producer.begin();
    bc.set_index_deadline(Instant::now() + Duration::from_secs(600));
    bc.defer_uncompiled_code.set(true);
    let (trace, result) = bc.push_transaction(transaction(2), true, true);
    result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
    bc.defer_uncompiled_code.set(false);
    let (block, id) = producer.finish(&bc);
    assert_eq!(follower.apply(&block).unwrap(), id);

    // Now the service has a record: what is allowed for its next request
    // is what its events took, and never more than its stated gas at its
    // own rate
    let stats = threads.reputation()[&account("idxslow")];
    assert_eq!((stats.events, stats.failed), (3, 3));
    let allowed = threads.estimate_ns(&request);
    let own_ceiling = (GAS as f64 * stats.ns_per_gas().unwrap()) as u64;
    assert!(
        allowed <= own_ceiling && allowed as f64 >= stats.mean_ns() * 0.99,
        "{allowed} {own_ceiling}"
    );
}

/// A transaction that is put off does not hold back the ones behind it:
/// the next from the queue is tried in the same block, and taken if there
/// is time for what it asks.
#[test]
fn a_transaction_put_off_does_not_hold_back_the_next() {
    use std::time::{Duration, Instant};
    let mut producer = Node::new("put-off", Mode::Threads);
    let mut follower = Node::new("put-off-follower", Mode::Threads);
    let (genesis_block, _) = producer.produce_genesis(Load::SlowIfAction);
    follower.apply(&genesis_block).unwrap();
    producer.threads().reserve.set(Duration::from_millis(10));
    let bc = producer.begin();
    bc.defer_uncompiled_code.set(true);
    // 5 ms to the deadline, 10 ms of them the reserve: no time for a
    // request of 20,000,000 gas (6 ms at the dearest rate)
    bc.set_index_deadline(Instant::now() + Duration::from_millis(5));
    let (_, result) = bc.push_transaction(failing_transaction(1), true, true);
    assert!(matches!(
        result.unwrap_err(),
        psinode_native::error::Error::Deferred(_)
    ));
    // The next asks only for an event of a service that cannot fail,
    // which is limited by count and not by time: taken
    let (trace, result) = bc.push_transaction(transaction(2), true, true);
    result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
    // and the one put off is put off again, as often as it is offered
    let (_, result) = bc.push_transaction(failing_transaction(1), true, true);
    assert!(matches!(
        result.unwrap_err(),
        psinode_native::error::Error::Deferred(_)
    ));
    bc.defer_uncompiled_code.set(false);
    let (block, id) = producer.finish(&bc);
    assert_eq!(block.transactions.len(), 1);
    assert_eq!(producer.threads().postponed.get(), 2);
    assert_eq!(follower.apply(&block).unwrap(), id);
}

/// `indexGasStated`: the sum of the gas stated in the transaction's index
/// requests so far, for the service that bills it. It begins again with
/// each transaction, the thread of the services that cannot fail adds
/// nothing, and an index service cannot call it.
#[test]
fn the_gas_a_transaction_states_can_be_read() {
    let mut producer = Node::new("billed", Mode::Threads);
    let mut follower = Node::new("billed-follower", Mode::Threads);
    let (genesis_block, _) = producer.produce_genesis(Load::Billed);
    follower.apply(&genesis_block).unwrap();
    let (block, id) = producer.produce(2);
    assert_eq!(follower.apply(&block).unwrap(), id);
    // Three requests of 1,000,000,000 (`idxa`, `idxb`, `idxfail`) and one
    // to `idxroot` on thread 1, which states none: in both transactions
    let read: Vec<u64> = stored(&producer.rows(DbId::Events2))
        .iter()
        .filter(|given| given.4 == 999_999)
        .map(|given| u64::from_le_bytes(given.2.as_ref().unwrap()[..8].try_into().unwrap()))
        .collect();
    assert_eq!(read, [3_000_000_000, 3_000_000_000]);
    assert_eq!(
        psinode_native::index_gas::rule("indexGasStated"),
        psinode_native::index_gas::Rule::Refused
    );
}

/// What a service is (one that cannot fail, or not) is what it was when
/// the block began, for the transaction that makes the request and for
/// the thread that indexes it alike: a flag set or taken away in a block
/// holds from the next block on, as the service's code does.
#[test]
fn a_service_is_what_it_was_when_the_block_began() {
    let mut producer = Node::new("class-parent", Mode::Threads);
    let mut follower = Node::new("class-parent-follower", Mode::Threads);
    let (genesis_block, _) = producer.produce_genesis(Load::Requests(1, 1, "idxlate", 0));
    follower.apply(&genesis_block).unwrap();
    let flag = |set: bool| {
        move |bc: &BlockContext| {
            let key = psibase::code_key(account("idxlate"));
            let mut row: CodeRow = bc.db.kv_get(CodeRow::DB, &key).unwrap().unwrap();
            if set {
                row.flags |= CodeRow::INDEX_CANNOT_FAIL;
            } else {
                row.flags &= !CodeRow::INDEX_CANNOT_FAIL;
            }
            bc.db.kv_put(CodeRow::DB, &key, &row).unwrap();
        }
    };
    let refused = "only an index service that cannot fail is indexed on the thread";

    // The flag is set in this block: a request in it is still refused
    let bc = producer.begin();
    flag(true)(&bc);
    let (_, result) = bc.push_transaction(transaction(1), true, true);
    let error = result.unwrap_err().to_string();
    assert!(error.contains(refused), "{error}");
    let (block, id) = producer.finish(&bc);
    assert_eq!(follower.apply_changing(&block, &flag(true)).unwrap(), id);
    // In the next block it is taken, and indexed
    let (block, id) = producer.produce(1);
    assert_eq!(follower.apply(&block).unwrap(), id);
    assert_eq!(stored(&producer.rows(DbId::Events1)).len(), 1);

    // The flag is taken away in this block: a request in it still goes to
    // thread 1 and is indexed as one that cannot fail
    let bc = producer.begin();
    flag(false)(&bc);
    let (trace, result) = bc.push_transaction(transaction(2), true, true);
    result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
    let (block, id) = producer.finish(&bc);
    assert_eq!(follower.apply_changing(&block, &flag(false)).unwrap(), id);
    assert_eq!(stored(&producer.rows(DbId::Events1)).len(), 2);
    assert_eq!(follower.events(), producer.events());
    // In the next block it is refused
    let bc = producer.begin();
    let (_, result) = bc.push_transaction(transaction(3), true, true);
    let error = result.unwrap_err().to_string();
    assert!(error.contains(refused), "{error}");
}

/// A failed event's row holds the event (its key and its value) and can be
/// read for an hour of block time. After that no read returns it, on a
/// node that still stores it and on one that has dropped it, so every node
/// reads the same and a node that follows reaches the same blocks.
#[test]
fn a_failed_event_is_read_for_an_hour() {
    let minutes = |n: i64| {
        psio::time::Duration::<psio::time::Seconds, u32>::from_ticks(u32::try_from(n * 60).unwrap())
    };
    let mut producer = Node::new("expiry", Mode::Threads);
    let mut inline = Node::new("expiry-inline", Mode::Inline);
    let mut follower = Node::new("expiry-follower", Mode::Threads);
    let (genesis_block, _) = producer.produce_genesis(Load::Expiry);
    inline.produce_genesis(Load::Expiry);
    follower.apply(&genesis_block).unwrap();
    let mut blocks = Vec::new();

    // Block 3: its event 2 fails
    let failed_at = genesis_block.header.time + minutes(1);
    blocks.push(producer.produce_at(failed_at, vec![failing_transaction(1)]));
    assert_eq!(record_of(&blocks[0].0).unwrap(), (3, vec![2]));
    let row = |node: &Node| -> Option<psibase::FailedIndexEventRow> {
        let rows = node.rows(DbId::Events3);
        let value = rows.get(&psio::to_key(&psibase::failed_index_event_key(3, 2)))?;
        Some(psio::from_pssz(value).unwrap())
    };
    let stored_row = row(&producer).unwrap();
    assert_eq!(stored_row.blockTime, failed_at);
    assert_eq!(stored_row.key, b"f");
    assert_eq!(stored_row.value.as_deref(), Some(&b"hello"[..]));
    assert_eq!(stored_row.service, account("idxfail"));
    let size = psio::to_pssz(&stored_row).len() as i32;

    // 59 minutes later it is read, every way
    blocks.push(producer.produce_at(failed_at + minutes(59), vec![transaction(2)]));
    assert!(row(&producer).is_some());
    // 61 minutes later it is not, and this node still stores it while the
    // transaction runs: it drops it at the end of that block
    blocks.push(producer.produce_at(failed_at + minutes(61), vec![transaction(3)]));
    assert!(row(&producer).is_none());
    // and it is not on a node that has dropped it
    blocks.push(producer.produce_at(failed_at + minutes(62), vec![transaction(4)]));

    // What each transaction read: by a scan from the start, from the end, below a key
    // and kvGet
    let read = |node: &Node| -> Vec<[i32; 4]> {
        stored(&node.rows(DbId::Events2))
            .iter()
            .map(|given| {
                let value = given.2.as_ref().unwrap();
                std::array::from_fn(|i| {
                    i32::from_le_bytes(value[4 * i..4 * i + 4].try_into().unwrap())
                })
            })
            .collect()
    };
    assert_eq!(read(&producer), [[-1; 4], [size; 4], [-1; 4], [-1; 4]]);

    for (n, (block, id)) in blocks.iter().enumerate() {
        assert_eq!(follower.apply(block).unwrap(), *id);
        let transactions = vec![if n == 0 {
            failing_transaction(1)
        } else {
            transaction(n as u32 + 1)
        }];
        assert_eq!(inline.produce_at(block.header.time, transactions).1, *id);
    }
    assert_eq!(follower.events(), producer.events());
    assert_eq!(inline.events(), producer.events());
    assert_eq!(read(&follower), read(&producer));
}

/// A node that begins on the state another node would send it as a
/// snapshot: `service`, `native` and the three `events` databases, row
/// for row, and nothing else of the other node.
fn joined_from(name: &str, source: &Node) -> Node {
    use psinode_native::fork_db::SnapshotSender;
    let mut node = Node::new(name, Mode::Threads);
    let mut sender = SnapshotSender::new(&source.system_context, source.revision.clone());
    let database = Database::new(node.shared.clone(), node.revision.clone());
    let session = database.start_write(node.writer.clone()).unwrap();
    while let Some(part) = sender.next().unwrap() {
        for (key, value) in &part.rows {
            database.kv_put_raw(part.db, key, value).unwrap();
        }
    }
    node.revision = database.get_modified_revision().unwrap();
    drop(session);
    node.next = source.next;
    node
}

/// The host function `sha256` gives SHA-256 in every kind of run (the
/// owner, 2026-12-09: "sha256 host call for all contexts is approved"): in
/// a transaction of a block (the chain's `transact` hashes), on index
/// threads 2 and 3, and for a service called in a transaction, in a trial
/// run, in a query, in a callback and in proof verification. In each a
/// service that expects another digest fails, so the comparison is made.
/// A node that follows reaches the same block.
#[test]
fn sha256_is_the_same_in_every_kind_of_run() {
    use psinode_native::db_mode::DbMode;
    use psinode_native::transaction_context::TransactionContext;
    let mut node = Node::new("sha", Mode::Threads);
    let mut follower = Node::new("sha-follower", Mode::Inline);
    let (genesis_block, _) = node.produce_genesis(Load::Sha);
    follower.apply(&genesis_block).unwrap();
    // A block: `transact` hashed in each transaction (or the transaction
    // would have failed); `idxsha` on thread 3 did not fail, `idxshabad`
    // on thread 2 did
    let (block, id) = node.produce(2);
    assert_eq!(record_of(&block), Some((4, vec![1, 3])));
    assert_eq!(follower.apply(&block).unwrap(), id);
    assert_eq!(failed_events(&node.rows(DbId::Events2)).len(), 2);
    assert!(failed_events(&node.rows(DbId::Events3)).is_empty());

    // A service that is called, in each mode a call can be in
    let run_in = |mode: DbMode, service: &str| -> Option<String> {
        let bc = node.begin();
        let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), mode);
        let _session = bc.db.start_write(node.writer.clone()).unwrap();
        tc.exec_non_trx_action(
            0,
            Action {
                sender: account(service),
                service: account(service),
                method: psibase::MethodNumber::from("run"),
                rawData: Vec::new(),
            },
        )
        .err()
        .map(|e| e.to_string())
    };
    for (name, mode) in [
        ("transaction", DbMode::transaction()),
        ("trial run", DbMode::speculative()),
        ("query", DbMode::rpc()),
        ("callback", DbMode::callback()),
    ] {
        assert_eq!(run_in(mode, "idxsha"), None, "{name}");
        let error =
            run_in(mode, "idxshabad").unwrap_or_else(|| panic!("{name}: a wrong digest was taken"));
        assert!(error.contains("unreachable"), "{name}: {error}");
    }

    // Proof verification is no mode a service is called in by its account:
    // an action there names code by its hash. As the node does it for a
    // transaction's claim:
    // the code the claim names by its hash is run in verify mode (the
    // hash of a module's stored stream, which is the one the first block
    // made of it)
    let verify = |module: &[u8]| {
        let stored = GenesisService::of_module(account("idxshav"), 0, 1, module).code;
        let code = psibase::sha256(&stored);
        let bc = node.begin();
        // (a proof is checked for the block its transaction names: the head)
        let head_num = bc.current.borrow().header.blockNum - 1;
        let transaction = Transaction {
            tapos: psibase::Tapos {
                refBlockIndex: psibase::recent_block_slots(head_num).0,
                // (room for the run: the hash of a megabyte and more)
                claimBudget: psibase::claim_gas::budget(
                    psibase::claim_gas::DEFAULT_PAIR,
                    &[1_000_000_000],
                )
                .unwrap(),
                ..Default::default()
            },
            actions: Vec::new(),
            claims: vec![Claim {
                verifier: code,
                rawData: Vec::new(),
            }],
        };
        let trx = Rc::new(SignedTransaction {
            transaction: psio::pssz::Nested::new(&transaction).unwrap(),
            proofs: vec![Vec::new()],
            subjectiveData: None,
        });
        bc.verify_proofs(
            trx.transaction.bytes(),
            &trx.proofs,
            None,
            None,
            &[],
            StatedGas::Held,
        )
        .1
        .map(|_| ())
        .map_err(|e| e.to_string())
    };
    assert_eq!(verify(&hashing_checker(false)), Ok(()));
    let error = verify(&hashing_checker(true)).unwrap_err();
    assert!(error.contains("unreachable"), "{error}");
    // (the same checks without the accepting return are no acceptance)
    assert_eq!(
        verify(&hashing(false, &[])).unwrap_err(),
        "the claim's code did not accept the proof"
    );
}

/// What `recorded_blocks_vectors` states of a node after a block: the
/// lines of the file for it.
fn recorded_lines(node: &Node, block: &Block, id: &Checksum256) -> Vec<String> {
    use psinode_native::fork_db::build_state_checksum;
    let hex = |bytes: &[u8]| -> String {
        if bytes.is_empty() {
            "-".to_string()
        } else {
            psio::hex::to_hex_lower(bytes)
        }
    };
    let num = block.header.blockNum;
    let mut lines = vec![
        format!(
            "block\t{num}\t{}\t{}",
            hex(id.as_ref()),
            hex(&psio::to_pssz(block))
        ),
        format!(
            "header\t{num}\t{}\t{}\t{}\t{}",
            block.header.time.ticks(),
            hex(block.header.previous.as_ref()),
            hex(block.header.trxHash.as_ref()),
            hex(block.header.eventMerkleRoot.as_ref()),
        ),
    ];
    lines.push(match record_of(block) {
        Some((count, failed)) => format!(
            "record\t{num}\t{count}\t{}",
            if failed.is_empty() {
                "-".to_string()
            } else {
                failed
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            }
        ),
        None => format!("record\t{num}\tnone\t-"),
    });
    for db in [DbId::Events1, DbId::Events2, DbId::Events3] {
        for (key, value) in node.rows(db) {
            lines.push(format!(
                "row\t{num}\t{}\t{}\t{}",
                db as u32,
                hex(&key),
                hex(&value)
            ));
        }
    }
    let checksum = build_state_checksum(&node.system_context, &node.revision).unwrap();
    lines.push(format!(
        "checksum\t{num}\t{}",
        hex(&psio::to_pssz(&checksum))
    ));
    lines
}

/// `trxHash` of a block by the rule, written out
/// (doc/consensus/block-sections.md, section 2): the SHA-256 of the root
/// of the tree over the block's leaves and of `proofHash`. A leaf for
/// each transaction, `SHA-256( 00 ‖ id ‖ SHA-256( list(S) ) )`; then one
/// for the record of failed events, `SHA-256( 02 ‖ F )`; then one for the
/// commits to delta sets, `SHA-256( 03 ‖ P )`. The tree over the leaves
/// `[a, b)` is the leaf where it is one, else the first 16 bytes of
/// `SHA-256( 01 ‖ previous ‖ le32(level) ‖ le32(index) ‖ left ‖ right )`
/// with `k` the largest power of two smaller than `b - a`, the two sides
/// the trees over `[a, a+k)` and `[a+k, b)`, `level = log2(k) + 1` and
/// `index = a / 2^level`.
fn trx_hash_by_the_rule(block: &Block) -> Checksum256 {
    use psibase::sha256;
    fn tree(previous: &Checksum256, leaves: &[Checksum256], a: usize, b: usize) -> Vec<u8> {
        if b - a == 1 {
            return leaves[a].to_vec();
        }
        let mut k = 1;
        while 2 * k < b - a {
            k *= 2;
        }
        let level = k.trailing_zeros() + 1;
        let mut bytes = vec![0x01];
        bytes.extend_from_slice(&previous[..]);
        bytes.extend_from_slice(&level.to_le_bytes());
        bytes.extend_from_slice(&((a >> level) as u32).to_le_bytes());
        bytes.extend_from_slice(&tree(previous, leaves, a, a + k));
        bytes.extend_from_slice(&tree(previous, leaves, a + k, b));
        sha256(&bytes)[..16].to_vec()
    }
    let list = |items: &[Vec<u8>]| {
        let mut out = (items.len() as u32).to_le_bytes().to_vec();
        for item in items {
            out.extend_from_slice(&(item.len() as u32).to_le_bytes());
            out.extend_from_slice(item);
        }
        out
    };
    let mut leaves: Vec<Checksum256> = block
        .transactions
        .iter()
        .zip(&block.subjectiveData)
        .map(|(transaction, subjective)| {
            let mut bytes = vec![0x00];
            bytes.extend_from_slice(&sha256(transaction.bytes())[..]);
            bytes.extend_from_slice(&sha256(&list(subjective))[..]);
            sha256(&bytes)
        })
        .collect();
    if let Some(record) = &block.failedEvents {
        leaves.push(sha256(&[&[0x02][..], record].concat()));
    }
    if let Some(commits) = &block.deltaCommits {
        leaves.push(sha256(&[&[0x03][..], &psio::to_pssz(commits)].concat()));
    }
    let mut hashed = if leaves.is_empty() {
        Vec::new()
    } else {
        tree(&block.header.previous, &leaves, 0, leaves.len())
    };
    hashed.extend_from_slice(&block.proofHash[..]);
    sha256(&hashed)
}

/// A chain of five recorded blocks with index requests, for a second
/// implementation: the bytes of each block, and what a node holds after
/// it. The file is `tests/data/index-block-vectors.txt`; its head says
/// what the lines are. The blocks are produced here and must be the
/// file's; then the file's own bytes are applied to a node that works on
/// threads and to one that works on the chain thread, and each must hold
/// what the file says. Written again with `PSINODE_WRITE_INDEX_VECTORS=1`.
#[test]
fn recorded_blocks_vectors() {
    const HEAD: &str = "\
# A chain of recorded blocks with index requests, for a second implementation (INDEX-THREADS.md, \"Vectors\").
# The test recorded_blocks_vectors (psinode-native/tests/index_threads.rs) produces the blocks, compares them
# with this file, and applies the bytes of this file to two more nodes.
#
# Lines, fields separated by a tab (\"-\": no bytes), in the order of the blocks:
#   block     number, the block's id, the block (psibase::Block, packed) in hexadecimal. A node that starts
#             empty and applies the blocks in order holds what the lines after each say.
#   header    number, time in seconds, previous, trxHash, eventMerkleRoot (the root the chain's
#             root service reported; zeros while the chain names none)
#   record    number, the count of index requests of the block, the numbers of the events that failed
#             (\"none\": the block has no record: it made no index request)
#   row       number, database (17, 18, 19), key, value: every row of the three events databases after
#             the block, in key order. Rows under 11 zero bytes are the table of failed events.
#   checksum  number, the state checksum of the state after the block (psibase::StateChecksum, packed)
#
# The chain. No block is signed and the producer is account 0. Block 2 is the genesis block: its one
# transaction is the boot action, with the code of every service (the test's transact, which is all a
# transaction runs, and the index services). For every transaction transact reads the count of idxa in
# database 19 and makes four index requests: idxa (thread 3, 1,000,000,000 gas), idxb (thread 2, the same
# gas; its key is the number indexEvent gave for idxa's request, its value the count that was read), idxfail
# (thread 3; it fails by a trap) and idxtree (thread 1, a service that cannot fail; no gas). A transaction
# with an action also writes the row of the configuration that names idxtree as the root service.
#   block 3  three transactions; the first names the root service (it is the root service from block 4)
#   block 4  two transactions; the header has idxtree's root
#   block 5  no transaction: the root service still ends the block
#   block 6  61 minutes after block 5, one transaction: the five rows of failed events of blocks 3 and 4
#            are erased and the block removes them; it adds its own
";
    let time = |seconds: i64| psibase::block_time_from_seconds(1_700_000_000 + seconds).unwrap();
    let plan: Vec<(BlockTime, Vec<SignedTransaction>)> = vec![
        (
            time(0),
            vec![failing_transaction(1), transaction(2), transaction(3)],
        ),
        (time(1), vec![transaction(4), transaction(5)]),
        (time(2), Vec::new()),
        (time(2 + 61 * 60), vec![transaction(6)]),
    ];
    let mut producer = Node::new("recorded", Mode::Threads);
    let mut lines = Vec::new();
    // What a producer puts in the header is the hash of the tree over
    // the body it made, by the rule: for a first block of one
    // transaction, blocks of several with a record of failed events, and
    // a block without a transaction.
    let mut leaves_seen = Vec::new();
    let mut held_to_the_rule = |block: &Block| {
        assert_eq!(
            block.header.trxHash,
            trx_hash_by_the_rule(block),
            "block {}: the header's trxHash is not that of the tree over its body",
            block.header.blockNum
        );
        leaves_seen.push((
            block.transactions.len(),
            block.failedEvents.is_some(),
            block.header.previous == Checksum256::default(),
        ));
    };
    let (genesis_block, id) = producer.produce_genesis(Load::Recorded);
    held_to_the_rule(&genesis_block);
    lines.extend(recorded_lines(&producer, &genesis_block, &id));
    for (time, transactions) in plan {
        let (block, id) = producer.produce_at(time, transactions);
        held_to_the_rule(&block);
        lines.extend(recorded_lines(&producer, &block, &id));
    }
    assert_eq!(
        leaves_seen,
        [
            (1, false, true),
            (3, true, false),
            (2, true, false),
            (0, false, false),
            (1, true, false)
        ],
        "(transactions, a record of failed events, the first block)"
    );
    let text = format!("{HEAD}{}\n", lines.join("\n"));
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/index-block-vectors.txt");
    if std::env::var_os("PSINODE_WRITE_INDEX_VECTORS").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let recorded = std::fs::read_to_string(&path).expect("tests/data/index-block-vectors.txt");
    assert!(
        recorded == text,
        "the blocks produced are not the recorded ones"
    );

    // What the chain is meant to show is in the file
    let field = |line: &str, n: usize| line.split('\t').nth(n).unwrap().to_string();
    let of = |kind: &str, num: u32| -> Vec<String> {
        recorded
            .lines()
            .filter(|line| {
                field(line, 0) == kind && line.split('\t').nth(1) == Some(&num.to_string())
            })
            .map(str::to_string)
            .collect()
    };
    let failed_prefix =
        psio::hex::to_hex_lower(&psio::to_key(&psibase::failed_index_event_prefix()));
    let failed_rows = |num: u32| {
        of("row", num)
            .iter()
            .filter(|line| field(line, 3).starts_with(&failed_prefix))
            .count()
    };
    assert_eq!(of("record", 2)[0], "record\t2\tnone\t-");
    assert_eq!(of("record", 3)[0], "record\t3\t12\t2,6,10");
    assert_eq!(of("record", 4)[0], "record\t4\t8\t2,6");
    assert_eq!(of("record", 5)[0], "record\t5\tnone\t-");
    assert_eq!(of("record", 6)[0], "record\t6\t4\t2");
    assert_eq!([3, 4, 5, 6].map(failed_rows), [3, 5, 5, 1]);
    let zeros = psio::hex::to_hex_lower(&[0u8; 32]);
    let root = |num: u32| field(&of("header", num)[0], 5);
    assert_eq!(root(3), zeros);
    // (idxtree's root: its count of events, then of the blocks it ended)
    assert!(root(4).starts_with("0500000001000000"), "{}", root(4));
    assert!(root(5).starts_with("0500000002000000"), "{}", root(5));
    assert!(root(6).starts_with("0600000003000000"), "{}", root(6));

    // The file's bytes, on two nodes that never saw the producer
    for mode in [Mode::Threads, Mode::Inline] {
        let mut node = Node::new(&format!("recorded-{mode:?}"), mode);
        let mut expected = recorded
            .lines()
            .filter(|line| !line.starts_with('#'))
            .peekable();
        let mut blocks = 0;
        while let Some(line) = expected.next() {
            assert_eq!(field(line, 0), "block");
            let block: Block =
                psio::from_pssz(&psio::hex::from_hex(&field(line, 3)).unwrap()).unwrap();
            let id = node
                .apply(&block)
                .unwrap_or_else(|e| panic!("block {}: {e}", block.header.blockNum));
            let mut ours = recorded_lines(&node, &block, &id).into_iter();
            assert_eq!(ours.next().as_deref(), Some(line));
            while expected
                .peek()
                .is_some_and(|line| !line.starts_with("block\t"))
            {
                assert_eq!(
                    ours.next().as_deref(),
                    expected.next(),
                    "{mode:?}, block {}",
                    block.header.blockNum
                );
            }
            assert_eq!(
                ours.next(),
                None,
                "{mode:?}, block {}: a line more than the file has",
                block.header.blockNum
            );
            blocks += 1;
        }
        assert_eq!(blocks, 5);
    }
}

/// Erased rows of the table of failed events are removed by blocks, the
/// same rows by the same block on every node (consensus): after the
/// block's last event, in key order from the start of the table, at most
/// `FAILED_INDEX_EVENT_REMOVALS` (64) and
/// `FAILED_INDEX_EVENT_REMOVALS_PER_FAILURE` (2) more for each row the
/// block added. A table with more erased rows than that is emptied over
/// several blocks, and in the meantime no read returns an erased row. A
/// block with no event removes too. Nodes with different pasts (one that
/// produced, one that works on the chain thread, one that follows, one
/// stopped and started with rows still to remove, one that joined on a
/// snapshot taken with rows still to remove) hold the same bytes in every
/// `events` database after every block.
#[test]
fn erased_rows_are_removed_by_blocks_the_same_on_every_node() {
    use psinode_native::fork_db::build_state_checksum;
    const FAILED: u32 = 200;
    assert_eq!(
        (
            psibase::FAILED_INDEX_EVENT_REMOVALS,
            psibase::FAILED_INDEX_EVENT_REMOVALS_PER_FAILURE
        ),
        (64, 2)
    );
    let minutes = |n: i64| {
        psio::time::Duration::<psio::time::Seconds, u32>::from_ticks(u32::try_from(n * 60).unwrap())
    };
    let mut producer = Node::new("removal", Mode::Threads);
    let mut inline = Node::new("removal-inline", Mode::Inline);
    let mut follower = Node::new("removal-follower", Mode::Threads);
    let mut stopped = Node::new("removal-stopped", Mode::Threads);
    let (genesis_block, _) = producer.produce_genesis(Load::Expiry);
    inline.produce_genesis(Load::Expiry);
    follower.apply(&genesis_block).unwrap();
    stopped.apply(&genesis_block).unwrap();
    let failed_rows = |node: &Node| failed_events(&node.rows(DbId::Events3));
    let checksum =
        |node: &Node| build_state_checksum(&node.system_context, &node.revision).unwrap();
    let t0 = genesis_block.header.time + minutes(1);

    // (time, transactions, rows of the table in `events3` after the block)
    let failing = |from: u32, count: u32| {
        (from..from + count)
            .map(failing_transaction)
            .collect::<Vec<_>>()
    };
    let plan: Vec<(psibase::BlockTime, Vec<SignedTransaction>, usize)> = vec![
        // Block 3: 200 events fail
        (t0, failing(1, FAILED), 200),
        // 59 minutes later: all are read, none is removed
        (t0 + minutes(59), vec![transaction(1001)], 200),
        // 61 minutes: all are erased. The transaction reads none of the
        // 200 the store holds; the block removes 64
        (t0 + minutes(61), vec![transaction(1002)], 136),
        // A block that fails an event itself: it reads none, adds one
        // row and removes 64 + 2
        (t0 + minutes(62), failing(1003, 1), 71),
        // The transaction reads the new row past 70 erased ones, by every
        // range call; the block removes 64
        (t0 + minutes(63), vec![transaction(1004)], 7),
        // A block with no transaction and no event removes the last 6
        (t0 + minutes(64), Vec::new(), 1),
        // Nothing is left to remove: the new row is not erased
        (t0 + minutes(65), Vec::new(), 1),
    ];
    let mut joined: Option<Node> = None;
    for (n, (time, transactions, left)) in plan.into_iter().enumerate() {
        let (block, id) = producer.produce_at(time, transactions.clone());
        assert_eq!(failed_rows(&producer).len(), left, "block {}", n + 3);
        assert_eq!(inline.produce_at(time, transactions).1, id);
        assert_eq!(follower.apply(&block).unwrap(), id);
        assert_eq!(stopped.apply(&block).unwrap(), id);
        if let Some(joined) = &mut joined {
            assert_eq!(joined.apply(&block).unwrap(), id);
        }
        // The same bytes on every node, and the same signed checksum
        let expected = producer.events();
        let signed = checksum(&producer);
        for node in [&inline, &follower, &stopped]
            .into_iter()
            .chain(joined.as_ref())
        {
            assert_eq!(node.events(), expected, "block {}", n + 3);
            assert_eq!(checksum(node), signed, "block {}", n + 3);
        }
        if n == 2 {
            // 136 erased rows are still state: one node stops and starts
            // here, and one joins on what a snapshot of this block holds
            stopped = stopped.restart(Mode::Inline);
            joined = Some(joined_from("removal-joined", &producer));
            assert_eq!(joined.as_ref().unwrap().events(), expected);
            assert_eq!(failed_rows(joined.as_ref().unwrap()).len(), 136);
        }
    }
    // Removed from the start of the table: what is left is the last row
    assert_eq!(failed_rows(&producer), [(6, 2, account("idxfail"))]);

    // What the transactions read by a scan from the start, from the end, below a key
    // (the table's range) and kvGet (the row of block 3, event 2): the
    // size of a row, or -1
    let size = psio::to_pssz(&psibase::FailedIndexEventRow {
        blockNum: 6,
        blockTime: t0 + minutes(62),
        eventNum: 2,
        service: account("idxfail"),
        emitter: psibase::TRANSACTION_SERVICE,
        key: b"f".to_vec(),
        value: Some(b"hello".to_vec()),
        gas: 1_000_000_000,
    })
    .len() as i32;
    let read = |node: &Node| -> Vec<[i32; 4]> {
        stored(&node.rows(DbId::Events2))
            .iter()
            .map(|given| {
                let value = given.2.as_ref().unwrap();
                std::array::from_fn(|i| {
                    i32::from_le_bytes(value[4 * i..4 * i + 4].try_into().unwrap())
                })
            })
            .collect()
    };
    let reads = read(&producer);
    assert_eq!(reads.len(), FAILED as usize + 4);
    // (block 3 reads the block before it, which has no row)
    assert!(reads[..FAILED as usize].iter().all(|read| *read == [-1; 4]));
    assert_eq!(
        reads[FAILED as usize..],
        [[size; 4], [-1; 4], [-1; 4], [size, size, size, -1]]
    );
}

/// An index service's instance lives for one block: what it keeps in its
/// memory and globals goes from event to event and from transaction to
/// transaction of the block, and is as the module gives it at the block's
/// first event. A node that was started in the middle of the chain, one
/// that only follows, and one that does the work on the chain thread store
/// what the node that ran straight through stores.
#[test]
fn an_instance_lives_for_a_block_on_every_node() {
    const BLOCKS: usize = 4;
    const PER_BLOCK: u32 = 5;
    let mut straight = Node::new("mem-straight", Mode::Threads);
    let mut inline = Node::new("mem-inline", Mode::Inline);
    let mut restarted = Node::new("mem-restarted", Mode::Threads);
    let mut late = Node::new("mem-late", Mode::Threads);
    let (genesis_block, _) = straight.produce_genesis(Load::Memory);
    inline.produce_genesis(Load::Memory);
    restarted.apply(&genesis_block).unwrap();
    late.apply(&genesis_block).unwrap();

    let mut blocks = Vec::new();
    for _ in 0..BLOCKS {
        let (block, id) = straight.produce(PER_BLOCK);
        assert_eq!(inline.produce(PER_BLOCK).1, id);
        // Each transaction: events 3k, 3k+1 to `idxmem`, 3k+2 to
        // `idxmemf`, whose third event of a block fails
        assert_eq!(record_of(&block).unwrap(), (3 * PER_BLOCK, vec![8]));
        blocks.push((block, id));
    }
    // `idxmem`: ten events a block, counted 1 to 10 in the global and in
    // memory, and from 1 again in the next block.
    let per_block: Vec<(u32, u32)> = (1..=2 * PER_BLOCK).map(|n| (n, n)).collect();
    assert_eq!(
        remembered(&straight.rows(DbId::Events2)),
        per_block.repeat(BLOCKS)
    );
    // `idxmemf`: five events a block. Its third fails and leaves nothing,
    // in the database or in memory: the fourth is counted 1.
    assert_eq!(
        remembered(&straight.rows(DbId::Events3)),
        [(1, 1), (2, 2), (1, 1), (2, 2)].repeat(BLOCKS)
    );
    // One instance of each service for a block, and one more of `idxmemf`
    // after its failure: nothing is made for an event.
    assert_eq!(straight.threads().stats().instances, 3 * BLOCKS as u64);
    assert_eq!(inline.threads().stats().instances, 3 * BLOCKS as u64);
    assert_eq!(inline.events(), straight.events());

    // A node that stops after the second block and starts again
    for (block, id) in &blocks[..2] {
        assert_eq!(restarted.apply(block).unwrap(), *id);
    }
    let mut restarted = restarted.restart(Mode::Threads);
    for (block, id) in &blocks[2..] {
        assert_eq!(restarted.apply(block).unwrap(), *id);
    }
    assert_eq!(restarted.events(), straight.events());
    // Each instance it made after it started was for a block's first
    // event of a service or after the block's marked event
    assert_eq!(restarted.threads().stats().instances, 3 * 2);

    // A node that follows from the start, on the chain thread from the
    // third block on
    for (block, id) in &blocks[..2] {
        assert_eq!(late.apply(block).unwrap(), *id);
    }
    let mut late = late.restart(Mode::Inline);
    for (block, id) in &blocks[2..] {
        assert_eq!(late.apply(block).unwrap(), *id);
    }
    assert_eq!(late.events(), straight.events());
}

/// The events of a transaction that is not in the block never reach an
/// index service (the node hands them over when the transaction is
/// applied, and a producer keeps every transaction that it ran and that
/// did not fail). So an instance never has to be taken back to where it
/// was.
#[test]
fn only_an_applied_transaction_reaches_an_index_service() {
    let mut producer = Node::new("applied-producer", Mode::Threads);
    let mut follower = Node::new("applied-follower", Mode::Threads);
    let (genesis_block, _) = producer.produce_genesis(Load::Memory);
    follower.apply(&genesis_block).unwrap();

    let bc = producer.begin();
    let mut applied = 0;
    for n in 1..=9u32 {
        if n == 4 {
            // It makes its three index requests and never ends: the wall
            // clock of the node that produces stops it
            let (_, result) = bc.push_transaction(endless_transaction(n), true, true);
            let error = result.unwrap_err().to_string();
            assert!(
                error.contains("timed out") || error.contains("imeout"),
                "{error}"
            );
        } else if n % 2 == 0 {
            // It makes its three index requests and then fails
            let (_, result) = bc.push_transaction(failing_transaction(n), true, true);
            assert!(result.is_err());
        } else {
            let (trace, result) = bc.push_transaction(transaction(n), true, true);
            result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
            applied += 1;
        }
    }
    let (block, id) = producer.finish(&bc);
    assert_eq!(applied, 5);
    assert_eq!(block.transactions.len(), 5);
    // The numbers the failed transactions took were given again
    assert_eq!(record_of(&block).unwrap(), (3 * applied, vec![8]));
    assert_eq!(producer.threads().stats().requests, u64::from(3 * applied));
    assert_eq!(
        remembered(&producer.rows(DbId::Events2)),
        (1..=2 * applied).map(|n| (n, n)).collect::<Vec<_>>()
    );
    assert_eq!(
        remembered(&producer.rows(DbId::Events3)),
        [(1, 1), (2, 2), (1, 1), (2, 2)]
    );
    assert_eq!(follower.apply(&block).unwrap(), id);
    assert_eq!(follower.events(), producer.events());
}

/// Index work streams: a thread indexes a transaction's events as soon as
/// the transaction is applied, while the block is still being built. The
/// chain thread never waits for it before the join, and the join waits for
/// all of it.
#[test]
fn events_are_indexed_while_the_block_is_built_and_the_join_waits_for_the_rest() {
    let mut node = Node::new("stream", Mode::Threads);
    let mut inline = Node::new("stream-inline", Mode::Inline);
    node.produce_genesis(Load::Standard);
    inline.produce_genesis(Load::Standard);

    let bc = node.begin();
    for n in 1..=9u32 {
        let (trace, result) = bc.push_transaction(transaction(n), true, true);
        result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
    }
    // Nothing closes the block. The threads finish what they were given:
    // the last request for thread 1 is event 34, for thread 2 event 33,
    // for thread 3 event 35.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let done = || {
        (1..=3)
            .map(|thread| bc.index_progress(thread).unwrap())
            .collect::<Vec<_>>()
    };
    while done() != [36, 34, 35] {
        assert!(
            std::time::Instant::now() < deadline,
            "not indexed while the block is open: {:?}",
            done()
        );
        std::thread::yield_now();
    }
    // One more transaction and the block is closed at once: the join waits
    // for its events
    let (trace, result) = bc.push_transaction(transaction(10), true, true);
    result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
    let (block, id) = node.finish(&bc);
    assert_eq!(record_of(&block).unwrap().0, 40);
    node.next = 10;
    assert_eq!(stored(&node.rows(DbId::Events3)).len(), 10);
    assert_eq!(stored(&node.rows(DbId::Events2)).len(), 10);
    assert_eq!(stored(&node.rows(DbId::Events1)).len(), 10);

    // The same block with all the work at the join
    assert_eq!(inline.produce(10).1, id);
    assert_eq!(inline.events(), node.events());
    // There a thread's work is the whole block's when it begins; on
    // threads it is whatever the chain thread got ahead by
    let stats = inline.threads().stats();
    assert_eq!((stats.max_queued, stats.max_queued_events), (10, 20));
    let stats = node.threads().stats();
    assert!(stats.max_queued >= 1 && stats.max_queued <= 10, "{stats:?}");
}

/// The chain thread does not wait for an index thread while it builds a
/// block: a block whose index work takes far longer than its transactions
/// is built at the pace of its transactions, and waits at the join.
#[test]
fn the_chain_thread_waits_for_an_index_thread_at_the_join_only() {
    let mut node = Node::new("no-wait", Mode::Threads);
    node.produce_genesis(Load::WithSlow);
    // Each transaction has an event that uses its 20,000,000 of gas
    let bc = node.begin();
    let began = std::time::Instant::now();
    for n in 1..=10u32 {
        let (trace, result) = bc.push_transaction(transaction(n), true, true);
        result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
    }
    let built = began.elapsed();
    let (block, _) = node.finish(&bc);
    let closed = began.elapsed();
    assert_eq!(record_of(&block).unwrap().0, 50);
    // The index work of thread 2 is not waited for while the ten
    // transactions run; it is waited for at the join
    assert!(built < closed / 2, "built in {built:?} of {closed:?}");
    assert!(node.threads().stats().max_queued > 1);
}

/// A key may be as long as a merkle event's (PB-E-O28: 64 bytes) and no
/// longer.
#[test]
fn a_key_is_at_most_64_bytes() {
    assert_eq!(psinode_native::index_threads::MAX_INDEX_KEY, 64);
    let mut node = Node::new("key-64", Mode::Threads);
    node.produce_genesis(Load::Key(64));
    let (block, _) = node.produce(1);
    // (indexed: no event failed, so the block has no record)
    assert!(record_of(&block).is_none());
    assert_eq!(node.threads().stats().requests, 1);
    let stored = node.rows(DbId::Events3);
    assert!(stored
        .values()
        .any(|row| row.windows(64).any(|w| w == [0u8; 64])));

    let mut node = Node::new("key-65", Mode::Threads);
    node.produce_genesis(Load::Key(65));
    let bc = node.begin();
    let (_, result) = bc.push_transaction(transaction(1), true, true);
    let error = result.unwrap_err().to_string();
    assert!(error.contains("index request key too long"), "{error}");
}

/// What the join costs the chain thread, and what index threads buy
/// (`cargo test --release -p psinode-native --test index_threads -- --ignored --nocapture`).
#[test]
#[ignore]
fn measure_the_join() {
    const BLOCKS: u32 = 40;
    const PER_BLOCK: u32 = 500;
    for (name, mode, load) in [
        (
            "no index threads, 1 request a transaction",
            Mode::None,
            Load::One,
        ),
        (
            "chain thread,     1 request a transaction",
            Mode::Inline,
            Load::One,
        ),
        (
            "index threads,    1 request a transaction",
            Mode::Threads,
            Load::One,
        ),
        (
            "no index threads, 4 requests a transaction",
            Mode::None,
            Load::Standard,
        ),
        (
            "chain thread,     4 requests a transaction",
            Mode::Inline,
            Load::Standard,
        ),
        (
            "index threads,    4 requests a transaction",
            Mode::Threads,
            Load::Standard,
        ),
        (
            "chain thread,     4 requests, one aborts     ",
            Mode::Inline,
            Load::Aborts,
        ),
        (
            "index threads,    4 requests, one aborts     ",
            Mode::Threads,
            Load::Aborts,
        ),
        (
            "chain thread,     4 requests, none fails     ",
            Mode::Inline,
            Load::Returns,
        ),
        (
            "index threads,    4 requests, none fails     ",
            Mode::Threads,
            Load::Returns,
        ),
        (
            "chain thread,     1 request, out of 1M gas   ",
            Mode::Inline,
            Load::Slow,
        ),
        (
            "index threads,    1 request, out of 1M gas   ",
            Mode::Threads,
            Load::Slow,
        ),
        (
            "index threads,    1 request, fails, value of 5 bytes",
            Mode::Threads,
            Load::Fails(5),
        ),
        (
            "index threads,    1 request, fails, value at the limit",
            Mode::Threads,
            Load::Fails(psinode_native::native_functions::MAX_UI_EVENT_SIZE as u32),
        ),
        (
            "no index threads, 3 requests, none fails    ",
            Mode::None,
            Load::Three,
        ),
        (
            "chain thread,     3 requests, none fails    ",
            Mode::Inline,
            Load::Three,
        ),
        (
            "index threads,    3 requests, none fails    ",
            Mode::Threads,
            Load::Three,
        ),
    ] {
        let mut node = Node::new("measure", mode);
        node.produce_genesis(load);
        // (modules are compiled in the first block)
        node.produce(PER_BLOCK);
        let before = (mode != Mode::None).then(|| node.threads().stats());
        // (each event of the slow load takes its millisecond)
        let (blocks, per_block) = if load == Load::Slow {
            (4, 250)
        } else {
            (BLOCKS, PER_BLOCK)
        };
        let began = std::time::Instant::now();
        for _ in 0..blocks {
            node.produce(per_block);
        }
        let elapsed = began.elapsed();
        let transactions = f64::from(blocks * per_block);
        print!(
            "{name}: {:7.0} transactions/s on the chain thread, {:6.1} us a transaction",
            transactions / elapsed.as_secs_f64(),
            elapsed.as_secs_f64() * 1e6 / transactions,
        );
        if let Some(before) = before {
            let after = node.threads().stats();
            let blocks = (after.blocks - before.blocks) as f64;
            println!(
                "; {:.0} gas an event; join {:7.0} us a block (max {} us); index work {:7.0} us a block, {:5.2} us an event, of which {:5.2} us its database transaction; {} requests, {} failed, {} instances; behind by at most {} transactions, {} events",
                (after.gas_used - before.gas_used) as f64 / (after.requests - before.requests) as f64,
                (after.join_ns - before.join_ns) as f64 / 1e3 / blocks,
                after.join_max_ns / 1000,
                (after.busy_ns - before.busy_ns) as f64 / 1e3 / blocks,
                (after.busy_ns - before.busy_ns) as f64 / 1e3 / (after.requests - before.requests) as f64,
                (after.transaction_ns - before.transaction_ns) as f64 / 1e3 / (after.requests - before.requests) as f64,
                after.requests - before.requests,
                after.failed - before.failed,
                after.instances - before.instances,
                after.max_queued,
                after.max_queued_events,
            );
            let parts = after.parts;
            if parts.failed_events != 0 {
                let each =
                    |d: std::time::Duration| d.as_secs_f64() * 1e6 / parts.failed_events as f64;
                println!(
                    "    a failed event: the call up to its failure {:6.2} us, new instance {:5.2} us, start {:5.2} us, dropping the instance {:5.2} us, the row of failed events {:5.2} us; a new execution context {:5.2} us (each of {} instances)",
                    each(parts.run),
                    each(parts.instantiate),
                    each(parts.start),
                    each(parts.drop),
                    each(parts.row),
                    parts.context.as_secs_f64() * 1e6 / after.instances as f64,
                    after.instances,
                );
            }
        } else {
            println!();
        }
    }
}

/// What each thing an index service can do costs in time and in gas, and
/// so what a gas is worth in time (`index_gas`). Not run by default:
///
/// `cargo test -r -p psinode-native --test index_threads measure_host_calls -- --ignored --nocapture`
#[test]
#[ignore]
fn measure_host_calls() {
    const BLOCKS: u32 = 10;
    let mut base = (0.0, 0.0);
    for (case, (name, turns, _, _)) in BENCH.iter().enumerate() {
        let mut node = Node::new("bench", Mode::Threads);
        node.produce_genesis(Load::Bench(case));
        node.produce(1);
        let before = node.threads().stats();
        for _ in 0..BLOCKS {
            node.produce(1);
        }
        let after = node.threads().stats();
        assert_eq!(after.failed, 0, "{name}");
        let turns = f64::from(BLOCKS * turns);
        let ns = (after.busy_ns - before.busy_ns) as f64 / turns;
        let gas = (after.gas_used - before.gas_used) as f64 / turns;
        if case == 0 {
            base = (ns, gas);
        }
        println!(
            "{name:48}: {ns:12.1} ns and {gas:10.0} gas a turn, {:7.3} ns a gas; less the loop: {:12.1} ns, {:10.0} gas, {:7.3} ns a gas",
            ns / gas,
            ns - base.0,
            gas - base.1,
            (ns - base.0) / (gas - base.1).max(1.0),
        );
    }
}

/// The changes a block made to an `events` database, as its state delta
/// must hold them: for each key the value after (`None`: removed).
type Changes = std::collections::BTreeMap<Vec<u8>, Option<Vec<u8>>>;

fn changes(before: &Map, after: &Map) -> Changes {
    let mut out = Changes::new();
    for (key, value) in after {
        if before.get(key) != Some(value) {
            out.insert(key.clone(), Some(value.clone()));
        }
    }
    for key in before.keys() {
        if !after.contains_key(key) {
            out.insert(key.clone(), None);
        }
    }
    out
}

/// What a delta holds for each database: for each key, the value after
/// (`None`: a remove record). `before`: the rows before, by the delta's
/// database number, for the part records.
fn delta_rows(
    bytes: &[u8],
    before: &dyn Fn(u32, &[u8]) -> Option<Vec<u8>>,
) -> std::collections::BTreeMap<u32, Changes> {
    use psinode_native::state_delta::{apply_part, Reader, Record};
    let mut out: std::collections::BTreeMap<u32, Changes> = Default::default();
    let mut reader = Reader::new(bytes).unwrap();
    while let Some(record) = reader.next().unwrap() {
        match record {
            Record::Put {
                database,
                key,
                value,
            } => {
                out.entry(database)
                    .or_default()
                    .insert(key.to_vec(), Some(value.to_vec()));
            }
            Record::Remove { database, key } => {
                out.entry(database).or_default().insert(key.to_vec(), None);
            }
            Record::Part {
                database,
                key,
                len,
                runs,
            } => {
                // (the rows of `native` and `service` are not looked at)
                if database < 3 {
                    continue;
                }
                let value = before(database, key).expect("a part record of a row that is there");
                let value = apply_part(&value, len, runs).unwrap();
                out.entry(database)
                    .or_default()
                    .insert(key.to_vec(), Some(value));
            }
        }
    }
    out
}

/// The `events` databases are state like any other (the owner,
/// 2026-12-09: "together, index databases are just state their deltas
/// need streamed like all other state"; doc/consensus/state-deltas.md,
/// section 14; header-v2.md, section 10).
///
/// A producer on index threads makes a state delta of every block. The
/// index threads' writes are in it, as delta databases 3, 4 and 5: the
/// rows of events that were indexed, the rows of the table of failed
/// events, the removals of erased rows, and nothing of an event that
/// failed. They entered the block's write log after the join, or they
/// would not be in a delta that was closed with the block. A node that
/// does the index work on the chain thread makes the same deltas, and its
/// headers name them, so it reaches the same block ids. A node built from
/// the deltas alone, which runs no service, holds the same three
/// databases byte for byte and the same roots in the state checksum, and
/// then runs the next block like any other node.
fn built_from_deltas(
    name: &str,
    load: Load,
    plan: Vec<(psibase::BlockTime, Vec<SignedTransaction>)>,
) -> [usize; 3] {
    use psinode_native::fork_db::build_state_checksum;
    use psinode_native::state_deltas::apply_block_deltas;
    let events_dbs = [DbId::Events1, DbId::Events2, DbId::Events3];
    let mut producer = Node::new(&format!("{name}-producer"), Mode::Threads).with_deltas();
    let mut inline = Node::new(&format!("{name}-inline"), Mode::Inline).with_deltas();
    let mut follower = Node::new(&format!("{name}-follower"), Mode::Threads).with_deltas();
    // (the block, its id, the three databases and the checksum after it)
    let mut chain = Vec::new();
    let (genesis_block, genesis_id) = producer.produce_genesis(load);
    assert_eq!(genesis_block.header.previousDelta, None);
    assert_eq!(inline.produce_genesis(load).1, genesis_id);
    assert_eq!(follower.apply(&genesis_block).unwrap(), genesis_id);
    let state = |node: &Node| {
        (
            events_dbs.map(|db| node.rows(db)),
            build_state_checksum(&node.system_context, &node.revision).unwrap(),
        )
    };
    chain.push((genesis_block, genesis_id, state(&producer)));
    // How many records of each kind of change the deltas held for the
    // three databases: puts of new rows, rows changed, removals
    let mut seen = [0usize; 3];
    for (time, transactions) in plan {
        let before = chain.last().unwrap().2.clone();
        let previous_id = chain.last().unwrap().1;
        let (block, id) = producer.produce_at(time, transactions.clone());
        // The header names the delta of the block before
        assert_eq!(
            block.header.previousDelta,
            Some(producer.deltas().reference(&previous_id).unwrap())
        );
        // The same delta, so the same header, where the chain thread
        // does the index work and on a node that follows
        assert_eq!(
            inline.produce_at(time, transactions).1,
            id,
            "block {}",
            block.header.blockNum
        );
        assert_eq!(
            follower.apply(&block).unwrap(),
            id,
            "block {}",
            block.header.blockNum
        );
        let after = state(&producer);
        assert_eq!(state(&inline), after);
        assert_eq!(state(&follower), after);

        // The block's delta holds exactly what the block changed in the
        // three databases
        let bytes = producer.deltas().bytes(&id).unwrap().unwrap();
        assert_eq!(inline.deltas().bytes(&id).unwrap().unwrap(), bytes);
        assert_eq!(follower.deltas().bytes(&id).unwrap().unwrap(), bytes);
        let held = delta_rows(&bytes, &|database, key| {
            before.0[database as usize - 3].get(key).cloned()
        });
        for (i, db) in events_dbs.iter().enumerate() {
            let number = psinode_native::state_delta::number_of(*db).unwrap();
            assert_eq!(number, 3 + i as u32);
            let changed = changes(&before.0[i], &after.0[i]);
            let held = held.get(&number).cloned().unwrap_or_default();
            // (a row written with the value it had is a record too)
            for (key, value) in &held {
                assert_eq!(
                    value.as_ref(),
                    after.0[i].get(key),
                    "block {} database {number}",
                    block.header.blockNum
                );
            }
            for (key, value) in &changed {
                assert_eq!(
                    held.get(key),
                    Some(value),
                    "block {} database {number}",
                    block.header.blockNum
                );
                match (before.0[i].contains_key(key), value) {
                    (false, Some(_)) => seen[0] += 1,
                    (true, Some(_)) => seen[1] += 1,
                    (_, None) => seen[2] += 1,
                }
            }
        }
        // (the history index is each node's own: in no delta)
        assert!(!held.contains_key(&2));
        chain.push((block, id, after));
    }

    // A node built from the deltas alone: of every block but the last,
    // whose delta no header names yet
    let mut joiner = Node::new(&format!("{name}-joiner"), Mode::Threads);
    let deltas: Vec<Vec<u8>> = chain[..chain.len() - 1]
        .iter()
        .map(|(_, id, _)| producer.deltas().bytes(id).unwrap().unwrap())
        .collect();
    let given: Vec<(&[u8], &psibase::BlockHeader)> = deltas
        .iter()
        .zip(&chain[1..])
        .map(|(bytes, (next, _, _))| (&bytes[..], &next.header))
        .collect();
    let joined = apply_block_deltas(&joiner.system_context, &joiner.writer, &given, None).unwrap();
    let (last_block, last_id, last_state) = chain.last().unwrap();
    let (_, joined_id, joined_state) = &chain[chain.len() - 2];
    assert_eq!(joined.head.blockId, *joined_id);
    joiner.revision = joiner.shared.get_head();
    joiner.head_id = Some(*joined_id);
    let built = state(&joiner);
    assert_eq!(
        built.0, joined_state.0,
        "the events databases of a node built from deltas"
    );
    assert_eq!(
        built.1, joined_state.1,
        "the state checksum of a node built from deltas"
    );
    assert!(built.1.eventsRoots.is_some());
    // It runs the next block on its index threads like any other node
    assert_eq!(joiner.apply(last_block).unwrap(), *last_id);
    assert_eq!(state(&joiner), *last_state);

    // And a node built from a snapshot of the same block holds the same
    let snapshot_source = {
        let mut source = Node::new(&format!("{name}-source"), Mode::Inline);
        for (block, id, _) in &chain[..chain.len() - 1] {
            assert_eq!(source.apply(block).unwrap(), *id);
        }
        source
    };
    let from_snapshot = joined_from(&format!("{name}-snapshot"), &snapshot_source);
    assert_eq!(events_dbs.map(|db| from_snapshot.rows(db)), joined_state.0);
    seen
}

#[test]
fn a_node_built_from_deltas_has_the_same_events_databases() {
    let minutes = |n: i64| {
        psio::time::Duration::<psio::time::Seconds, u32>::from_ticks(u32::try_from(n * 60).unwrap())
    };
    let t0 = psibase::BlockTime::from_ticks(1_800_000_000);
    let failing = |from: u32, count: u32| {
        (from..from + count)
            .map(failing_transaction)
            .collect::<Vec<_>>()
    };
    // The table of failed events: 200 rows added, erased an hour later
    // and removed by the blocks after (64 a block, and two more for each
    // event the block fails)
    let seen = built_from_deltas(
        "deltas-removal",
        Load::Expiry,
        vec![
            (t0 + minutes(1), failing(1, 200)),
            (t0 + minutes(60), vec![transaction(1001)]),
            (t0 + minutes(62), vec![transaction(1002)]),
            (t0 + minutes(63), failing(1003, 1)),
            (t0 + minutes(64), vec![transaction(1004)]),
            (t0 + minutes(65), Vec::new()),
            (t0 + minutes(66), Vec::new()),
            (t0 + minutes(67), vec![transaction(1005)]),
        ],
    );
    assert!(seen[0] >= 201 && seen[1] > 0, "{seen:?}");
    assert_eq!(seen[2], 200, "every erased row left by a remove record");

    // All three threads: `idxroot` on thread 1, `idxb` on thread 2,
    // `idxa` and `idxfail` (whose events fail) on thread 3
    let seen = built_from_deltas(
        "deltas-standard",
        Load::Standard,
        (1..=5u32)
            .map(|n| {
                (
                    t0 + minutes(n as i64),
                    (0..n).map(|i| transaction(10 * n + i)).collect(),
                )
            })
            .collect(),
    );
    assert!(seen[0] > 0, "{seen:?}");
}

/// `tests/data/index-refusal-vectors.txt`: which `indexEvent` calls are
/// refused, for a second implementation. Every `call` line is run against
/// the node's rule, as a node that applies a block and as one that builds
/// it; the text after `#` is held to the node's error. The `code` lines
/// are held to the flag's constants and the row's bytes. With
/// `PSINODE_WRITE_INDEX_VECTORS` set the texts and the rows' bytes are
/// written; the cases and their outcomes are the file's and are never
/// written by the test.
#[test]
fn index_refusal_vectors() {
    use psinode_native::error::Error;
    use psinode_native::index_threads::check_index_request;
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/index-refusal-vectors.txt");
    let recorded = std::fs::read_to_string(&path).expect("tests/data/index-refusal-vectors.txt");
    let write = std::env::var_os("PSINODE_WRITE_INDEX_VECTORS").is_some();

    // The target of a call: an account whose CodeRow in the parent
    // block's state has the line's flags ("-": no row).
    let known: Vec<&str> = {
        let mut known = Vec::new();
        for line in recorded.lines().filter(|line| line.starts_with("call\t")) {
            let flags = line.split('\t').nth(2).unwrap();
            if !known.contains(&flags) {
                known.push(flags);
            }
        }
        known
    };
    assert!(known.len() <= 26);
    let target = |flags: &str| -> AccountNumber {
        if flags == "-" {
            return account("idxvnone");
        }
        let at = known.iter().position(|known| *known == flags).unwrap();
        let name = format!("idxv{}", (b'a' + at as u8) as char);
        let account = account(&name);
        assert_ne!(account.value, 0);
        account
    };
    let row_of = |account: AccountNumber, flags: u64| CodeRow {
        codeNum: account,
        flags,
        codeHash: [1; 32].into(),
        vmType: 0,
        vmVersion: 0,
    };

    let mut node = Node::new("refusal-vectors", Mode::None);
    node.produce_genesis(Load::One);
    // A block that leaves the rows
    {
        let bc = node.begin();
        for flags in known.iter().filter(|flags| **flags != "-") {
            let row = row_of(target(flags), flags.parse().unwrap());
            bc.db.kv_put(DbId::Native, &row.key(), &row).unwrap();
        }
        node.finish(&bc);
    }
    let bc = node.begin();
    let emitter = account("transact");

    let mut text = String::new();
    let (mut calls, mut refused, mut postponed) = (0, 0, 0);
    let mut spans = 0;
    let (mut stated, mut numbered) = (0, 0);
    for (at, line) in recorded.lines().enumerate() {
        let at = at + 1;
        if line.starts_with('#') || line.is_empty() {
            text += line;
            text.push('\n');
            continue;
        }
        let (fields, comment) = match line.split_once("\t# ") {
            Some((fields, comment)) => (fields, Some(comment)),
            None => (line, None),
        };
        let f: Vec<&str> = fields.split('\t').collect();
        match f[0] {
            "call" => {
                assert_eq!(f.len(), 15, "line {at}");
                let n = |i: usize| -> u32 {
                    f[i].parse()
                        .unwrap_or_else(|_| panic!("line {at}, field {}", i + 1))
                };
                let (thread, gas, key_len, value_len, flags) =
                    (n(1), f[3].parse::<u64>().unwrap(), n(4), n(5), n(6));
                let (events, events_trx, cannot_fail, cannot_fail_trx, per_trx, per_block) =
                    (n(7), n(8), n(9), n(10), n(11), n(12));
                assert!(
                    events_trx <= events
                        && cannot_fail_trx <= cannot_fail
                        && cannot_fail <= events
                        && cannot_fail_trx <= events_trx,
                    "line {at}: counts"
                );
                let service = target(f[2]);
                let key = vec![7u8; key_len as usize];
                let value = vec![9u8; value_len as usize];
                let run = |producing: bool| -> (&'static str, String) {
                    bc.max_cannot_fail_for_test(per_block, per_trx);
                    bc.index_counts_for_test(events, events_trx, cannot_fail, cannot_fail_trx);
                    bc.defer_uncompiled_code.set(producing);
                    let result = check_index_request(thread, gas, key_len, value_len, flags)
                        .and_then(|()| {
                            let value = if flags & 1 != 0 {
                                None
                            } else {
                                Some(value.as_slice())
                            };
                            bc.emit_index_event(emitter, gas, thread, service, &key, value)
                        });
                    match result {
                        Ok(number) => {
                            assert_eq!(number, events, "line {at}: the number of the request");
                            ("accept", String::new())
                        }
                        Err(Error::Deferred(why)) => ("postpone", why),
                        Err(e) => ("refuse", e.to_string()),
                    }
                };
                let (applies, error) = run(false);
                let (produces, _) = run(true);
                assert_eq!(applies, f[13], "line {at}: {line}\n{error}");
                assert_eq!(produces, f[14], "line {at}: {line}");
                assert!(applies != "accept" || produces == "accept", "line {at}");
                calls += 1;
                refused += usize::from(applies == "refuse");
                postponed += usize::from(produces == "postpone");
                if write {
                    text += fields;
                    if !error.is_empty() {
                        text += "\t# ";
                        text += &error;
                    }
                    text.push('\n');
                } else {
                    assert_eq!(
                        comment.unwrap_or(""),
                        error,
                        "line {at}: the error's text (PSINODE_WRITE_INDEX_VECTORS=1 writes it)"
                    );
                }
            }
            "span" => {
                // The host function itself, in a transaction of a block:
                // `transact` has one page of memory and makes the call.
                assert_eq!(f.len(), 8, "line {at}");
                let n = |i: usize| -> u32 {
                    f[i].parse()
                        .unwrap_or_else(|_| panic!("line {at}, field {}", i + 1))
                };
                assert_eq!(n(1), 65536, "line {at}: the test's transact has one page");
                assert_eq!((n(2), n(3)), (32, 2), "line {at}: the test's key");
                let mut node = Node::new(&format!("refusal-span-{at}"), Mode::None);
                node.produce_genesis(Load::Span(n(4), n(5), n(6)));
                let bc = node.begin();
                let (_, result) = bc.push_transaction(transaction(1), true, true);
                let (applies, error) = match result {
                    Ok(_) => ("accept", String::new()),
                    Err(e) => (
                        "refuse",
                        e.to_string().lines().next().unwrap_or("").to_string(),
                    ),
                };
                assert_eq!(applies, f[7], "line {at}: {line}\n{error}");
                spans += 1;
                if write {
                    text += fields;
                    if !error.is_empty() {
                        text += "\t# ";
                        text += &error;
                    }
                    text.push('\n');
                } else {
                    assert_eq!(
                        comment.unwrap_or(""),
                        error,
                        "line {at}: the error's text (PSINODE_WRITE_INDEX_VECTORS=1 writes it)"
                    );
                }
            }
            "stated" => {
                // Two requests of a transaction and what `indexGasStated`
                // says after them: the transaction fails on any other sum.
                assert_eq!(f.len(), 4, "line {at}");
                let n = |i: usize| -> u64 {
                    f[i].parse()
                        .unwrap_or_else(|_| panic!("line {at}, field {}", i + 1))
                };
                let run = |name: &str, sum: u64| {
                    let mut node = Node::new(&format!("refusal-stated-{at}-{name}"), Mode::None);
                    node.produce_genesis(Load::Stated(n(1), n(2), sum));
                    let bc = node.begin();
                    bc.push_transaction(transaction(1), true, true)
                        .1
                        .map_err(|e| e.to_string())
                };
                run("sum", n(3)).unwrap_or_else(|e| panic!("line {at}: {line}\n{e}"));
                // (the test can tell: any other number fails it)
                assert!(
                    run(
                        "other",
                        n(1).wrapping_add(n(2))
                            .wrapping_add(u64::from(n(1).checked_add(n(2)).is_some()))
                    )
                    .is_err(),
                    "line {at}"
                );
                stated += 1;
                text += line;
                text.push('\n');
            }
            "trx" => {
                // The number each request carries in the node, in a
                // block begun as the node begins one: the start-of-block
                // call, then the block's transactions.
                assert_eq!(f.len(), 3, "line {at}");
                let mut node = Node::new(&format!("refusal-trx-{at}"), Mode::None);
                let block: u32 = f[1].parse().unwrap();
                if block != 2 {
                    assert_eq!(block, 3, "line {at}: block 2 or 3");
                    node.produce_genesis(Load::One);
                }
                let bc = node.begin();
                assert_eq!(bc.current.borrow().header.blockNum, block, "line {at}");
                *bc.trial_index.borrow_mut() = Some(Vec::new());
                bc.call_start_block().unwrap();
                if block == 2 {
                    bc.push_transaction(genesis(Load::One), false, true)
                        .1
                        .unwrap();
                }
                for n in 1..=2 {
                    bc.push_transaction(transaction(n), true, true).1.unwrap();
                }
                let requests = bc.trial_index.borrow_mut().take().unwrap();
                let numbers: Vec<String> = requests
                    .iter()
                    .map(|(_, request)| request.trx_num.to_string())
                    .collect();
                assert_eq!(numbers.join(","), f[2], "line {at}: {line}");
                numbered += 1;
                text += line;
                text.push('\n');
            }
            "code" => {
                match f[1] {
                    "row" => {
                        let flags: u64 = f[2].parse().unwrap();
                        let row = row_of(account("idxvec"), flags);
                        let bytes = psio::to_pssz(&row);
                        if write {
                            text += &format!(
                                "code\trow\t{flags}\t{}\n",
                                psio::hex::to_hex(&bytes).to_lowercase()
                            );
                            continue;
                        }
                        assert_eq!(psio::hex::to_hex(&bytes).to_lowercase(), f[3], "line {at}");
                        let back: CodeRow = psio::from_pssz(&bytes).unwrap();
                        assert_eq!(back.flags, flags, "line {at}: the row keeps its flags");
                    }
                    "running" => {
                        let mask: u64 = f[3].parse().unwrap();
                        let ours = match f[2] {
                            "chain" => CodeRow::CHAIN_SERVICE_FLAGS,
                            "local" => CodeRow::LOCAL_SERVICE_FLAGS,
                            other => panic!("line {at}: {other}"),
                        };
                        assert_eq!(mask, ours, "line {at}");
                        assert_eq!(mask & CodeRow::INDEX_CANNOT_FAIL, 0, "line {at}");
                    }
                    "name" => {
                        let info = psibase::ServiceInfo {
                            flags: vec![f[2].to_string()],
                            ..Default::default()
                        };
                        assert_eq!(
                            info.parse_flags(),
                            f[3].parse::<u64>().unwrap(),
                            "line {at}"
                        );
                        assert_eq!(info.parse_flags(), CodeRow::INDEX_CANNOT_FAIL, "line {at}");
                    }
                    other => panic!("line {at}: {other}"),
                }
                text += line;
                text.push('\n');
            }
            other => panic!("line {at}: {other}"),
        }
    }
    if write {
        std::fs::write(&path, &text).unwrap();
    }
    // (the file has every rule: see its sections)
    assert!(
        calls >= 140 && refused >= 60 && postponed >= 10,
        "{calls} calls, {refused} refused, {postponed} postponed"
    );
    assert!(spans >= 4, "{spans} span lines");
    assert!(
        stated >= 3 && numbered == 2,
        "{stated} stated lines, {numbered} trx lines"
    );
    println!("index-refusal-vectors: {calls} calls, {refused} refused on every node, {postponed} postponed by a producer");
}

/// A number of `getSequence`: the block's time in seconds, the root, the
/// count.
fn sequence(seconds: u32, root: u8, count: u32) -> u64 {
    (u64::from(seconds) << 32) | (u64::from(root) << 24) | u64::from(count)
}

/// What `idxseq` stored ([`sequencing`]): for each event that did not
/// fail, the two numbers of the transaction that made it and the two of
/// the event.
fn sequenced(rows: &Map) -> Vec<[u64; 4]> {
    let rows = rows_of(rows, "idxseq");
    let count = rows
        .get(&b"n"[..])
        .map_or(0, |n| u32::from_le_bytes(n[..].try_into().unwrap()));
    let number = |bytes: &[u8]| u64::from_le_bytes(bytes.try_into().unwrap());
    (0..count)
        .map(|i| {
            let key = |tag: u8| [&[tag][..], &i.to_le_bytes()].concat();
            let given = &rows[&key(b'e')];
            // (the event's value is the last of the action: 17 bytes)
            let given = &given[given.len() - 17..];
            assert_eq!(given[16], 0, "an event that fails stores nothing");
            let own = &rows[&key(b's')];
            [
                number(&given[..8]),
                number(&given[8..16]),
                number(&own[..8]),
                number(&own[8..]),
            ]
        })
        .collect()
}

/// A transaction with an action of this many bytes.
fn transaction_of(n: u32, action: usize) -> SignedTransaction {
    signed(Transaction {
        tapos: Tapos {
            expiration: psibase::TimePointSec::from_ticks(i64::from(n)),
            ..Default::default()
        },
        actions: vec![Action {
            rawData: vec![0; action],
            ..Default::default()
        }],
        claims: Vec::new(),
    })
}

/// `getSequence` (gofractally/psibase#2580): the block's time, the root and a
/// count per root. A transaction that is not in the block and an index
/// request that fails leave no trace on the count, so a node that applies
/// the block (and never runs the transaction that failed) has the same
/// numbers.
#[test]
fn sequence_numbers_are_the_same_on_every_node() {
    let mut node = Node::new("sequence", Mode::Threads);
    let mut inline = Node::new("sequence-inline", Mode::Inline);
    let mut follower = Node::new("sequence-follower", Mode::Threads);
    let load = Load::Sequence;
    let (genesis_block, _) = node.produce_genesis(load);
    inline.produce_genesis(load);
    follower.apply(&genesis_block).unwrap();
    // Each transaction and whether it is in the block
    let produce = |node: &mut Node, transactions: &[(SignedTransaction, bool)]| {
        let bc = node.begin();
        for (transaction, included) in transactions {
            let (trace, result) = bc.push_transaction(transaction.clone(), true, true);
            assert_eq!(result.is_ok(), *included, "{trace}");
        }
        node.finish(&bc)
    };
    let mut expected = Vec::new();
    let mut times = std::collections::BTreeSet::new();
    let mut next = 0;
    for _ in 0..2 {
        let transactions = [
            // counts 0 and 1; its event on thread 2: counts 0 and 1
            (transaction(next + 1), true),
            // fails after its two calls: not in the block
            (transaction_of(next + 2, 1000), false),
            // counts 2 and 3; its event fails after its two calls
            (transaction_of(next + 3, 500), true),
            // counts 4 and 5; its event: counts 2 and 3
            (transaction(next + 4), true),
        ];
        next += 4;
        let (block, id) = produce(&mut node, &transactions);
        assert_eq!(block.transactions.len(), 3);
        // (the event that failed is marked in the block's record)
        assert_eq!(record_of(&block).map(|(_, failed)| failed.len()), Some(1));
        // (the block's time in whole seconds: one second after its parent's)
        let b = psinode_native::native_functions::sequence_seconds(block.header.time);
        assert!(times.insert(b), "two blocks in one second");
        expected.push([
            sequence(b, 0, 0),
            sequence(b, 0, 1),
            sequence(b, 2, 0),
            sequence(b, 2, 1),
        ]);
        expected.push([
            sequence(b, 0, 4),
            sequence(b, 0, 5),
            sequence(b, 2, 2),
            sequence(b, 2, 3),
        ]);
        assert_eq!(sequenced(&node.rows(DbId::Events2)), expected);
        assert_eq!(produce(&mut inline, &transactions).1, id);
        // A node that follows is given the three transactions of the block
        assert_eq!(follower.apply(&block).unwrap(), id);
        assert_eq!(sequenced(&follower.rows(DbId::Events2)), expected);
    }
    assert_eq!(follower.events(), node.events());
    assert_eq!(inline.events(), node.events());
}

/// What `idxseq` stored as [`sharing`]: for each event that did not fail,
/// the first number it was given and the 1,024th.
fn shared(rows: &Map) -> Vec<[u64; 2]> {
    let rows = rows_of(rows, "idxseq");
    let count = rows
        .get(&b"n"[..])
        .map_or(0, |n| u32::from_le_bytes(n[..].try_into().unwrap()));
    let number = |bytes: &[u8]| u64::from_le_bytes(bytes.try_into().unwrap());
    (0..count)
        .map(|i| {
            let own = &rows[&[&b"s"[..], &i.to_le_bytes()].concat()];
            [number(&own[..8]), number(&own[8..])]
        })
        .collect()
}

/// The share of an index request (gofractally/psibase#2655): each request
/// is answered 1,024 times, whatever the requests before it in the block
/// took, and the call after that fails that request alone. What a failed
/// request took is put back, so a node that follows has the same numbers.
#[test]
fn an_index_request_takes_no_more_than_its_share_of_sequence_numbers() {
    let mut node = Node::new("share", Mode::Threads);
    let mut inline = Node::new("share-inline", Mode::Inline);
    let mut follower = Node::new("share-follower", Mode::Threads);
    let load = Load::SequenceShare;
    let (genesis_block, _) = node.produce_genesis(load);
    inline.produce_genesis(load);
    follower.apply(&genesis_block).unwrap();
    let produce = |node: &mut Node, transactions: &[SignedTransaction]| {
        let bc = node.begin();
        for transaction in transactions {
            let (trace, result) = bc.push_transaction(transaction.clone(), true, true);
            assert!(result.is_ok(), "{trace}");
        }
        node.finish(&bc)
    };
    let transactions = [
        // its event takes the whole share: counts 0 to 1,023
        transaction(1),
        // its event asks for one number more and fails
        transaction_of(2, 500),
        // its events have shares of their own, from where the first ended
        transaction(3),
        transaction(4),
    ];
    let (block, id) = produce(&mut node, &transactions);
    assert_eq!(block.transactions.len(), 4);
    // (the event that failed, and no other, is marked in the block's record)
    assert_eq!(record_of(&block).map(|(_, failed)| failed.len()), Some(1));
    let b = psinode_native::native_functions::sequence_seconds(block.header.time);
    // (1,024 written out: not the node's constant)
    let expected = vec![
        [sequence(b, 2, 0), sequence(b, 2, 1023)],
        [sequence(b, 2, 1024), sequence(b, 2, 2047)],
        [sequence(b, 2, 2048), sequence(b, 2, 3071)],
    ];
    assert_eq!(shared(&node.rows(DbId::Events2)), expected);
    assert_eq!(produce(&mut inline, &transactions).1, id);
    assert_eq!(shared(&inline.rows(DbId::Events2)), expected);
    assert_eq!(follower.apply(&block).unwrap(), id);
    assert_eq!(shared(&follower.rows(DbId::Events2)), expected);
}
