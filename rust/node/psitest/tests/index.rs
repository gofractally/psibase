//! Index requests on a test chain (`psinode-native/INDEX-THREADS.md`;
//! gofractally/psibase#2405), through what a test module is given: the
//! tester's host functions and nothing else.
//!
//! A test module is written here as text for each test: it makes a chain,
//! pushes transactions, finishes blocks and writes what it reads (traces,
//! rows, whole databases) to its standard output, which the test reads.
//! The services are the ones the node's own tests use
//! (`psinode-native/tests/common/index_services.rs`).

#[path = "../../psinode-native/tests/common/index_services.rs"]
mod index_services;

use index_services::*;
use psibase::{
    AccountNumber, Action, Block, CodeRow, DbId, FailedIndexEventRow, GenesisActionData,
    GenesisService, IndexConfigRow, SignedTransaction, StatusRow, Tapos, Transaction,
    TransactionTrace,
};
use psinode_native::index_threads::unpack_record;
use std::collections::BTreeMap;
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

type Map = BTreeMap<Vec<u8>, Vec<u8>>;

/// What a step of a module wrote.
#[derive(Debug)]
enum Said {
    Trace(TransactionTrace),
    Row(Option<Vec<u8>>),
    Rows(Map),
}

impl Said {
    fn error(&self) -> Option<String> {
        match self {
            Said::Trace(trace) => trace.error_text().map(|text| text.to_string()),
            other => panic!("not a trace: {other:?}"),
        }
    }
    fn row(&self) -> Option<&Vec<u8>> {
        match self {
            Said::Row(row) => row.as_ref(),
            other => panic!("not a row: {other:?}"),
        }
    }
    fn rows(&self) -> &Map {
        match self {
            Said::Rows(rows) => rows,
            other => panic!("not rows: {other:?}"),
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Trace,
    Row,
    Rows,
}

/// A test module, step by step.
struct Script {
    body: String,
    data: String,
    next: usize,
    time: u32,
    kinds: Vec<Kind>,
}

const RESULT: usize = 1 << 20;
const DATA: usize = 8 << 20;

impl Script {
    fn new() -> Script {
        Script {
            body: String::new(),
            data: String::new(),
            next: DATA,
            time: 1_700_000_000,
            kinds: Vec::new(),
        }
    }

    fn bytes(&mut self, bytes: &[u8]) -> (usize, usize) {
        let at = self.next;
        let text: String = bytes.iter().map(|byte| format!("\\{byte:02x}")).collect();
        self.data += &format!("  (data (i32.const {at}) \"{text}\")\n");
        self.next += bytes.len() + 8;
        (at, bytes.len())
    }

    /// `startBlock`, a second after the block before.
    fn start(&mut self) {
        self.time += 1;
        self.body += &format!(
            "    (call $startBlock (local.get $c) (i32.const {}) (i64.const 0) (i32.const 0) (i32.const 0))\n",
            self.time
        );
    }

    /// `finishBlock`
    fn finish(&mut self) {
        self.body += "    (call $finishBlock (local.get $c))\n";
    }

    /// `pushTransaction`; the module writes the trace. Returns the number
    /// of the step.
    fn push(&mut self, transaction: &SignedTransaction) -> usize {
        let (at, len) = self.bytes(&psio::to_pssz(transaction));
        self.body += &format!(
            "    (call $result (call $pushTransaction (local.get $c) (i32.const {at}) (i32.const {len})))\n"
        );
        self.said(Kind::Trace)
    }

    /// A block of `count` transactions that have no action. Returns the
    /// steps of their traces.
    fn block(&mut self, numbers: std::ops::Range<u32>) -> Vec<usize> {
        self.start();
        let steps = numbers.map(|n| self.push(&transaction(n))).collect();
        self.finish();
        steps
    }

    /// `kvGet`; the module writes the row.
    fn get(&mut self, db: DbId, key: &[u8]) -> usize {
        let (at, len) = self.bytes(key);
        self.body += &format!(
            "    (call $result (call $kvGet (local.get $c) (i32.const {}) (i32.const {at}) (i32.const {len})))\n",
            db as u32
        );
        self.said(Kind::Row)
    }

    /// `kvPut` and `commitState` (not while a block is built).
    fn put(&mut self, db: DbId, key: &[u8], value: &[u8]) {
        let (key, key_len) = self.bytes(key);
        let (value, value_len) = self.bytes(value);
        self.body += &format!(
            "    (call $kvPut (local.get $c) (i32.const {}) (i32.const {key}) (i32.const {key_len}) (i32.const {value}) (i32.const {value_len}))\n    (call $commitState (local.get $c))\n",
            db as u32
        );
    }

    /// Every row of a database, read with `kvGreaterEqual`.
    fn dump(&mut self, db: DbId) -> usize {
        self.body += &format!(
            "    (call $dump (local.get $c) (i32.const {}))\n",
            db as u32
        );
        self.said(Kind::Rows)
    }

    fn said(&mut self, kind: Kind) -> usize {
        self.kinds.push(kind);
        self.kinds.len() - 1
    }

    fn text(&self) -> String {
        format!(
            r#"(module
  (import "psibase" "createChain" (func $createChain (param i64 i64 i64 i64) (result i32)))
  (import "psibase" "startBlock" (func $startBlock (param i32 i32 i64 i32 i32)))
  (import "psibase" "finishBlock" (func $finishBlock (param i32)))
  (import "psibase" "commitState" (func $commitState (param i32)))
  (import "psibase" "pushTransaction" (func $pushTransaction (param i32 i32 i32) (result i32)))
  (import "psibase" "kvGet" (func $kvGet (param i32 i32 i32 i32) (result i32)))
  (import "psibase" "kvGreaterEqual" (func $kvGreaterEqual (param i32 i32 i32 i32 i32) (result i32)))
  (import "psibase" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32)))
  (import "psibase" "getResult" (func $getResult (param i32 i32 i32) (result i32)))
  (import "psibase" "getKey" (func $getKey (param i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "fd_write" (func $fd_write (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
  (memory (export "memory") 512)
{data}
  ;; Writes all of it to the standard output
  (func $write (param $p i32) (param $n i32)
    (block $done
      (loop $more
        (br_if $done (i32.eqz (local.get $n)))
        (i32.store (i32.const 64) (local.get $p))
        (i32.store (i32.const 68) (local.get $n))
        (if (call $fd_write (i32.const 1) (i32.const 64) (i32.const 1) (i32.const 96)) (then (call $exit (i32.const 3))))
        (local.set $p (i32.add (local.get $p) (i32.load (i32.const 96))))
        (local.set $n (i32.sub (local.get $n) (i32.load (i32.const 96))))
        (br $more))))
  ;; A size in four bytes and then as many bytes; the size -1 for nothing
  (func $out (param $p i32) (param $n i32)
    (i32.store (i32.const 80) (local.get $n))
    (call $write (i32.const 80) (i32.const 4))
    (if (i32.ne (local.get $n) (i32.const -1)) (then (call $write (local.get $p) (local.get $n)))))
  ;; What the call before left for getResult
  (func $result (param $n i32)
    (if (i32.eq (local.get $n) (i32.const -1))
      (then (call $out (i32.const 0) (i32.const -1)))
      (else
        (drop (call $getResult (i32.const {RESULT}) (local.get $n) (i32.const 0)))
        (call $out (i32.const {RESULT}) (local.get $n)))))
  ;; Every row: its key and its value, then nothing
  (func $dump (param $c i32) (param $db i32)
    (local $len i32) (local $n i32)
    (block $done
      (loop $next
        (local.set $n (call $kvGreaterEqual (local.get $c) (local.get $db) (i32.const 4096) (local.get $len) (i32.const 0)))
        (br_if $done (i32.eq (local.get $n) (i32.const -1)))
        (local.set $len (call $getKey (i32.const 4096) (i32.const 1024)))
        (call $out (i32.const 4096) (local.get $len))
        (call $result (local.get $n))
        ;; (the next key in order: this one and a zero byte)
        (i32.store8 (i32.add (i32.const 4096) (local.get $len)) (i32.const 0))
        (local.set $len (i32.add (local.get $len) (i32.const 1)))
        (br $next)))
    (call $out (i32.const 0) (i32.const -1)))
  (func (export "_start") (local $c i32)
    (local.set $c (call $createChain (i64.const 134217728) (i64.const 134217728)
                                     (i64.const 134217728) (i64.const 134217728)))
{body}    (call $exit (i32.const 0))))
"#,
            data = self.data,
            body = self.body,
        )
    }

    /// Runs the module in the tester and reads what each step wrote.
    fn run(&self, name: &str) -> Vec<Said> {
        let path =
            std::env::temp_dir().join(format!("psitest-index-{}-{name}.wat", std::process::id()));
        std::fs::write(&path, self.text()).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_psitest-rs"))
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env_remove("PSITEST_TIMEOUT")
            .env_remove("PSITEST_DEBUG_MODULE")
            .spawn()
            .expect("psitest-rs starts");
        // (read while it runs: what it writes is more than a pipe holds)
        let mut out = child.stdout.take().unwrap();
        let mut err = child.stderr.take().unwrap();
        let out = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            out.read_to_end(&mut bytes).unwrap();
            bytes
        });
        let err = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = err.read_to_string(&mut text);
            text
        });
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().expect("wait") {
                break status;
            }
            if start.elapsed() > Duration::from_secs(600) {
                let _ = child.kill();
                let _ = child.wait();
                panic!("psitest-rs did not end in 600 s");
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let (out, err) = (out.join().unwrap(), err.join().unwrap());
        let _ = std::fs::remove_file(&path);
        assert_eq!(status.code(), Some(0), "{err}");
        let mut at = 0;
        let mut frame = || -> Option<Vec<u8>> {
            let len = u32::from_le_bytes(out[at..at + 4].try_into().unwrap());
            at += 4;
            if len == u32::MAX {
                return None;
            }
            at += len as usize;
            Some(out[at - len as usize..at].to_vec())
        };
        let said: Vec<Said> = self
            .kinds
            .iter()
            .map(|kind| match kind {
                Kind::Trace => Said::Trace(
                    psio::from_pssz(&frame().expect("a trace")).expect("a packed trace"),
                ),
                Kind::Row => Said::Row(frame()),
                Kind::Rows => {
                    let mut rows = Map::new();
                    while let Some(key) = frame() {
                        rows.insert(key, frame().expect("a value"));
                    }
                    Said::Rows(rows)
                }
            })
            .collect();
        assert_eq!(at, out.len(), "the module wrote more than its steps");
        said
    }
}

fn signed(transaction: Transaction) -> SignedTransaction {
    SignedTransaction {
        transaction: psio::pssz::Nested::new(&transaction).unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    }
}

/// A transaction that has no action (the `transact` of these chains makes
/// its index requests for every transaction).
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

/// The transaction that boots a chain with `transact` and these services
/// (name, flags, code).
fn genesis(transact: Vec<u8>, services: Vec<(&str, u64, Vec<u8>)>) -> SignedTransaction {
    let mut all = vec![GenesisService {
        service: psibase::TRANSACTION_SERVICE,
        flags: CodeRow::IS_PRIVILEGED,
        vmType: 0,
        vmVersion: 1,
        code: transact,
    }];
    all.extend(
        services
            .into_iter()
            .map(|(name, flags, code)| GenesisService {
                service: account(name),
                flags,
                vmType: 0,
                vmVersion: 1,
                code,
            }),
    );
    let data = GenesisActionData {
        memo: String::new(),
        services: all,
        debug: None,
    };
    signed(Transaction {
        tapos: Default::default(),
        actions: vec![Action {
            rawData: psio::to_pssz(&data),
            ..Default::default()
        }],
        claims: Vec::new(),
    })
}

/// The index services of these tests. None is privileged; `idxtree` is a
/// service that cannot fail.
fn services() -> Vec<(&'static str, u64, Vec<u8>)> {
    vec![
        ("idxa", 0, store(DbId::Events3, false)),
        ("idxb", 0, store(DbId::Events2, false)),
        ("idxfail", 0, failing(DbId::Events3, "unreachable")),
        ("idxtree", CodeRow::INDEX_CANNOT_FAIL, tree(0, 0)),
    ]
}

const SECOND: u64 = 1_000_000_000;

/// What every transaction asks: `idxa` on thread 3, `idxb` on thread 2,
/// `idxfail` on thread 3, `idxtree` (the merkle-like service: it cannot
/// fail, counts its events and the blocks it ended, and reports both as
/// its root) on thread 1.
fn standard() -> Vec<(u64, u32, &'static str)> {
    vec![
        (SECOND, 3, "idxa"),
        (SECOND, 2, "idxb"),
        (2_000_000, 3, "idxfail"),
        (0, 1, "idxtree"),
    ]
}

/// The failed events a block's record marks: (count of events, the failed).
fn record_of(block: &Block) -> Option<(u32, Vec<u32>)> {
    let record = block.failedEvents.as_ref()?;
    let (count, words) = unpack_record(record).ok()?;
    Some((
        count,
        (0..count)
            .filter(|n| words[*n as usize / 64] >> (n % 64) & 1 != 0)
            .collect(),
    ))
}

fn blocks(rows: &Map) -> Vec<Block> {
    // (a row of the block log is a stored block: block-sections.md, section 11)
    rows.values()
        .map(|bytes| psibase::from_stored(bytes).expect("a block"))
        .collect()
}

fn count(row: Option<&Vec<u8>>) -> u32 {
    u32::from_le_bytes(row.expect("a row")[..4].try_into().unwrap())
}

fn rows_of(rows: &Map, service: &str) -> Map {
    let prefix = psio::to_key(&account(service));
    rows.iter()
        .filter(|(key, _)| key.starts_with(&prefix))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

fn failed(rows: &Map) -> Vec<FailedIndexEventRow> {
    let prefix = psio::to_key(&psibase::failed_index_event_prefix());
    rows.iter()
        .filter(|(key, _)| key.starts_with(&prefix))
        .map(|(key, value)| {
            let row: FailedIndexEventRow = psio::from_pssz(value).unwrap();
            assert_eq!(*key, psio::to_key(&row.key()));
            row
        })
        .collect()
}

/// The root `idxtree` reports: its count of events, then of blocks ended.
fn root_of(events: u32, ended: u32) -> [u8; 32] {
    let mut root = [0u8; 32];
    root[..4].copy_from_slice(&events.to_le_bytes());
    root[4..8].copy_from_slice(&ended.to_le_bytes());
    root
}

/// A test chain indexes: the events of a finished block are in the
/// databases of the threads their requests named, under each service's
/// account; a test reads those databases by their numbers; a service in a
/// transaction reads them as the block before left them; a failed event is
/// in the block's record and in the table of failed events under account
/// 0, and leaves no row of its service.
#[test]
fn a_block_of_a_test_chain_is_indexed() {
    let mut script = Script::new();
    script.start();
    let boot = script.push(&genesis(
        requesting(&standard(), Some(&key_of("idxa", b"n"))),
        services(),
    ));
    script.finish();
    let first = script.block(1..3);
    // (read between two blocks: what the finished block left)
    let between = script.get(DbId::Events3, &key_of("idxa", b"n"));
    let second = script.block(3..4);
    let (events1, events2, events3) = (
        script.dump(DbId::Events1),
        script.dump(DbId::Events2),
        script.dump(DbId::Events3),
    );
    let in_service = script.get(DbId::Service, &key_of("idxa", b"n"));
    let log = script.dump(DbId::BlockLog);
    let said = script.run("indexed");

    assert_eq!(said[boot].error(), None);
    for step in first.iter().chain(&second) {
        assert_eq!(said[*step].error(), None);
    }
    let (events1, events2, events3) = (
        said[events1].rows(),
        said[events2].rows(),
        said[events3].rows(),
    );
    // `idxa`: its count and its three events, in the database of thread 3
    // and not in `service`
    assert_eq!(count(said[between].row()), 2);
    assert_eq!(count(events3.get(&key_of("idxa", b"n"))), 3);
    assert_eq!(rows_of(events3, "idxa").len(), 1 + 3);
    assert_eq!(said[in_service].row(), None);
    // `idxb`, on thread 2: the value of each of its events is `idxa`'s
    // count as the transaction read it by the database's number, which is
    // the count the block before left (none, none, then 2)
    let values: Vec<Vec<u8>> = (0..3u32)
        .map(|i| {
            let mut key = key_of("idxb", b"e");
            key.extend(i.to_le_bytes());
            let action: Action = psio::from_pssz(&events2[&key]).unwrap();
            assert_eq!(action.method, psibase::MethodNumber::from("index"));
            // (emitter, key, value, ...)
            let (_, _, value): (AccountNumber, Vec<u8>, Option<Vec<u8>>) =
                psio::from_pssz::<(
                    AccountNumber,
                    Vec<u8>,
                    Option<Vec<u8>>,
                    u32,
                    u64,
                    u32,
                    psibase::BlockTime,
                )>(&action.rawData)
                .map(|given| (given.0, given.1, given.2))
                .unwrap();
            value.unwrap()
        })
        .collect();
    assert_eq!(
        values,
        [
            u32::MAX.to_le_bytes().to_vec(),
            u32::MAX.to_le_bytes().to_vec(),
            2u32.to_le_bytes().to_vec()
        ]
    );
    assert_eq!(events2.len(), 1 + 3);
    // `idxtree`, on thread 1: its count. No root service is named, so it
    // ended no block
    assert_eq!(count(events1.get(&key_of("idxtree", b"n"))), 3);
    assert_eq!(events1.get(&key_of("idxtree", b"b")), None);
    // `idxfail` failed three times: nothing of it is stored, the node's
    // rows are under account 0, and the blocks' records mark the events
    assert!(rows_of(events3, "idxfail").is_empty());
    let rows = failed(events3);
    assert_eq!(
        rows.iter()
            .map(|row| (row.blockNum, row.eventNum, row.service, row.gas))
            .collect::<Vec<_>>(),
        [
            (3, 2, account("idxfail"), 2_000_000),
            (3, 6, account("idxfail"), 2_000_000),
            (4, 2, account("idxfail"), 2_000_000)
        ]
    );
    assert_eq!(events3.len(), 4 + 3);
    let blocks = blocks(said[log].rows());
    let records: Vec<_> = blocks
        .iter()
        .map(|block| (block.header.blockNum, record_of(block)))
        .collect();
    assert_eq!(
        records,
        [
            (2, None),
            (3, Some((8, vec![2, 6]))),
            (4, Some((4, vec![2])))
        ],
        "the block that boots the chain, then the two"
    );
    // Without a root service the header's root is not the index's
    assert!(blocks
        .iter()
        .all(|block| block.header.eventMerkleRoot == [0u8; 32]));
}

/// The host function `sha256` on a test chain: the chain's `transact`
/// hashes in every transaction and would fail it on a digest that is not
/// SHA-256's; an index service on thread 3 hashes too; one on thread 2
/// expects another digest and fails, so the comparison is made.
#[test]
fn a_test_chain_has_the_sha256_host_function() {
    let mut script = Script::new();
    script.start();
    let boot = script.push(&genesis(
        hashing(false, &[(SECOND, 3, "idxsha"), (SECOND, 2, "idxshabad")]),
        vec![
            ("idxsha", 0, hashing(false, &[])),
            ("idxshabad", 0, hashing(true, &[])),
        ],
    ));
    script.finish();
    let steps = script.block(1..3);
    let (events2, events3) = (script.dump(DbId::Events2), script.dump(DbId::Events3));
    let log = script.dump(DbId::BlockLog);
    let said = script.run("sha256");

    assert_eq!(said[boot].error(), None);
    for step in &steps {
        assert_eq!(said[*step].error(), None);
    }
    assert_eq!(
        failed(said[events2].rows())
            .iter()
            .map(|row| (row.eventNum, row.service))
            .collect::<Vec<_>>(),
        [(1, account("idxshabad")), (3, account("idxshabad"))]
    );
    assert!(failed(said[events3].rows()).is_empty());
    let blocks = blocks(said[log].rows());
    assert_eq!(record_of(&blocks[1]), Some((4, vec![1, 3])));
}

/// The chain names a root service (`IndexConfigRow`): from the next block
/// the tester ends every block for it (`endBlock`), also one without a
/// transaction, and the header has the root it reported. The row's limits
/// hold on a test chain too.
#[test]
fn a_test_chain_has_a_root_service_and_the_limits() {
    let mut script = Script::new();
    script.start();
    script.push(&genesis(requesting(&standard(), None), services()));
    script.finish();
    let before = script.block(1..3);
    let row = IndexConfigRow {
        eventRootService: account("idxtree"),
        ..Default::default()
    };
    script.put(
        DbId::Native,
        &psio::to_key(&row.key()),
        &psio::to_pssz(&row),
    );
    let named = script.block(3..5);
    let empty = script.block(0..0);
    let more = script.block(5..6);
    let status = script.get(DbId::Native, &psio::to_key(&psibase::status_key()));
    let events1 = script.dump(DbId::Events1);
    // At most one request a transaction to the services that cannot
    // fail, and none at all: the second refuses every transaction here
    let row = IndexConfigRow {
        maxCannotFailEventsPerTransaction: 0,
        ..row
    };
    script.put(
        DbId::Native,
        &psio::to_key(&row.key()),
        &psio::to_pssz(&row),
    );
    let refused = script.block(6..7);
    let log = script.dump(DbId::BlockLog);
    let said = script.run("root");

    for step in before.iter().chain(&named).chain(&empty).chain(&more) {
        assert_eq!(said[*step].error(), None);
    }
    let blocks = blocks(said[log].rows());
    let roots: Vec<_> = blocks
        .iter()
        .map(|block| (block.header.blockNum, block.header.eventMerkleRoot))
        .collect();
    assert_eq!(
        roots,
        [
            (2, [0u8; 32]),
            // (two events; no root service yet)
            (3, [0u8; 32]),
            // (the block that began with the row: four events, one block ended)
            (4, root_of(4, 1)),
            // (no transaction, and ended)
            (5, root_of(4, 2)),
            (6, root_of(5, 3)),
            // (its one transaction was refused: ended all the same)
            (7, root_of(5, 4)),
        ]
    );
    let events1 = said[events1].rows();
    assert_eq!(count(events1.get(&key_of("idxtree", b"n"))), 5);
    assert_eq!(count(events1.get(&key_of("idxtree", b"b"))), 3);
    let status: StatusRow = psio::from_pssz(said[status].row().unwrap()).unwrap();
    assert_eq!(status.current.eventMerkleRoot, root_of(5, 3));
    let error = said[refused[0]].error().expect("refused");
    assert!(
        error.contains("transaction exceeds maxCannotFailEventsPerTransaction (0)"),
        "{error}"
    );
}

/// A service built with the Rust service library (`rust/test_indexer`:
/// `#[psibase::service]`, two tables, nothing of index threads in it) is
/// indexed on a test chain as it is. Ignored because this workspace does
/// not build wasm services:
///
///     (in rust/test_indexer) cargo psibase build
///     PSINODE_TEST_INDEXER_WASM=<target>/wasm32-wasip1/release/test-indexer.wasm \
///         cargo test -p psitest --test index library -- --ignored
#[test]
#[ignore]
fn a_service_built_with_the_library_is_indexed_on_a_test_chain() {
    let library = std::fs::read(
        std::env::var("PSINODE_TEST_INDEXER_WASM").expect("PSINODE_TEST_INDEXER_WASM"),
    )
    .unwrap();
    let mut asked = standard();
    asked[0] = (SECOND, 3, "idxlib");
    let mut all = services();
    all.push(("idxlib", 0, library));
    let mut script = Script::new();
    script.start();
    script.push(&genesis(requesting(&asked, None), all));
    script.finish();
    let pushed: Vec<usize> = script
        .block(1..4)
        .into_iter()
        .chain(script.block(4..6))
        .collect();
    let events3 = script.dump(DbId::Events3);
    let service = script.dump(DbId::Service);
    let said = script.run("library");
    for step in pushed {
        assert_eq!(said[step].error(), None);
    }
    let events3 = said[events3].rows();
    // The row of its count (table 0) and a row for each of its five
    // events (table 1), under its account
    let own = rows_of(events3, "idxlib");
    assert_eq!(own.len(), 1 + 5);
    let table = |index: u16| psio::to_key(&(account("idxlib"), index, 0u8));
    let counts: Vec<_> = own
        .iter()
        .filter(|(key, _)| key.starts_with(&table(0)))
        .collect();
    assert_eq!(counts.len(), 1);
    assert_eq!(counts[0].1[counts[0].1.len() - 4..], 5u32.to_le_bytes());
    assert_eq!(
        own.keys().filter(|key| key.starts_with(&table(1))).count(),
        5
    );
    // Only `idxfail` failed
    assert_eq!(failed(events3).len(), 5);
    assert_eq!(events3.len(), own.len() + 5);
    assert!(rows_of(said[service].rows(), "idxlib").is_empty());
}
