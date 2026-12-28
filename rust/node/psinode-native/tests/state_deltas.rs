//! State deltas on real block contexts and real fork databases
//! (`src/state_deltas.rs`, `doc/consensus/state-deltas.md`): a producer
//! whose `transact` writes and removes the rows each transaction names,
//! a second node that validates its blocks, and a third that joins by
//! applying the deltas and runs no service until it is at the head.

mod common;
use common::Scratch;
use psibase::{
    AccountNumber, Action, BlockTime, Checksum256, CodeRow, GenesisActionData, GenesisService,
    SignedBlock, SignedTransaction, StateDeltaRef, Tapos, Transaction,
};
use psinode_native::db::{ConstRevisionPtr, Database, SharedDatabase};
use psinode_native::fork_db::{execute_block, ForkDb};
use psinode_native::state_delta::{self, Reader, Record};
use psinode_native::state_deltas::{self, StateDeltas};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::collections::BTreeMap;
use std::rc::Rc;

/// A `transact` that runs the script a transaction carries after the
/// marker `DLT!`, on the `service` database: `01 klen key vlen(2) value`
/// puts a row, `02 klen key` removes one, `03` fails, `04 klen key len(4)
/// byte` puts a row of `len` bytes that are all `byte`, `00` ends. A
/// transaction without the marker (the genesis transaction, `startBlock`)
/// does nothing.
const TRANSACT: &str = r#"
(module
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvPut" (func $put (param i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "kvRemove" (func $kvRemove (param i32 i32 i32)))
  (memory (export "memory") 64)
  (func $kvPut (param i32 i32 i32 i32 i32)
    (drop (call $put (local.get 0) (local.get 1) (local.get 2) (local.get 3) (local.get 4) (i32.const 0))))
  ;; (the transaction is placed at 1024 for processTransaction)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32))
  (func (export "processTransaction") (param $at i32) (param $size i32)
    (local $p i32) (local $end i32) (local $h i32) (local $op i32)
    (local $klen i32) (local $vlen i32) (local $v i32)
    (local.set $end (i32.add (i32.const 1024) (local.get $size)))
    (local.set $p (i32.const 1024))
    (block $found
      (loop $scan
        (if (i32.ge_u (i32.add (local.get $p) (i32.const 4)) (local.get $end)) (then (return)))
        (br_if $found (i32.eq (i32.load align=1 (local.get $p)) (i32.const 0x21544c44)))
        (local.set $p (i32.add (local.get $p) (i32.const 1)))
        (br $scan)))
    (local.set $p (i32.add (local.get $p) (i32.const 4)))
    (local.set $h (call $kvOpen (i32.const 0) (i32.const 0) (i32.const 0) (i32.const 3)))
    (loop $ops
      (local.set $op (i32.load8_u (local.get $p)))
      (if (i32.eqz (local.get $op)) (then (return)))
      (if (i32.eq (local.get $op) (i32.const 3)) (then (unreachable)))
      (local.set $klen (i32.load8_u (i32.add (local.get $p) (i32.const 1))))
      (local.set $p (i32.add (local.get $p) (i32.const 2)))
      (local.set $v (i32.add (local.get $p) (local.get $klen)))
      (if (i32.eq (local.get $op) (i32.const 2))
        (then
          (call $kvRemove (local.get $h) (local.get $p) (local.get $klen))
          (local.set $p (local.get $v))))
      (if (i32.eq (local.get $op) (i32.const 1))
        (then
          (local.set $vlen (i32.load16_u align=1 (local.get $v)))
          (call $kvPut (local.get $h) (local.get $p) (local.get $klen)
            (i32.add (local.get $v) (i32.const 2)) (local.get $vlen))
          (local.set $p (i32.add (i32.add (local.get $v) (i32.const 2)) (local.get $vlen)))))
      (if (i32.eq (local.get $op) (i32.const 4))
        (then
          (local.set $vlen (i32.load align=1 (local.get $v)))
          (memory.fill (i32.const 2097152) (i32.load8_u (i32.add (local.get $v) (i32.const 4))) (local.get $vlen))
          (call $kvPut (local.get $h) (local.get $p) (local.get $klen) (i32.const 2097152) (local.get $vlen))
          (local.set $p (i32.add (local.get $v) (i32.const 5)))))
      (br $ops))))
"#;

#[derive(Clone)]
enum Op {
    Put(&'static [u8], Vec<u8>),
    Remove(&'static [u8]),
    Fail,
    Fill(Vec<u8>, u32, u8),
}

fn signed(transaction: Transaction) -> SignedTransaction {
    SignedTransaction {
        transaction: psio::pssz::Nested::new(&transaction).unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    }
}

fn genesis() -> SignedTransaction {
    let data = GenesisActionData {
        debug: None,
        memo: String::new(),
        services: vec![GenesisService::of_module(
            psibase::TRANSACTION_SERVICE,
            CodeRow::IS_PRIVILEGED,
            1,
            &wat::parse_str(TRANSACT).unwrap(),
        )],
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

/// A transaction that carries a script; `n` makes it another one.
fn script(n: u32, ops: &[Op]) -> SignedTransaction {
    let mut data = b"DLT!".to_vec();
    for op in ops {
        match op {
            Op::Put(key, value) => {
                data.extend_from_slice(&[1, key.len() as u8]);
                data.extend_from_slice(key);
                data.extend_from_slice(&(value.len() as u16).to_le_bytes());
                data.extend_from_slice(value);
            }
            Op::Remove(key) => {
                data.extend_from_slice(&[2, key.len() as u8]);
                data.extend_from_slice(key);
            }
            Op::Fail => data.push(3),
            Op::Fill(key, len, byte) => {
                data.extend_from_slice(&[4, key.len() as u8]);
                data.extend_from_slice(key);
                data.extend_from_slice(&len.to_le_bytes());
                data.push(*byte);
            }
        }
    }
    data.push(0);
    signed(Transaction {
        tapos: Tapos {
            expiration: psibase::TimePointSec::from_ticks(i64::from(n)),
            ..Default::default()
        },
        actions: vec![Action {
            rawData: data,
            ..Default::default()
        }],
        claims: Vec::new(),
    })
}

fn time(n: u32) -> BlockTime {
    BlockTime::from_ticks(1_800_000_000 + n)
}

type State = BTreeMap<(u32, Vec<u8>), Vec<u8>>;

/// Every row of the covered databases at `revision`.
fn state_of(shared: &SharedDatabase, revision: &ConstRevisionPtr) -> State {
    let database = Database::new(shared.clone(), revision.clone());
    let _reading = database.start_read().unwrap();
    let mut state = State::new();
    for db in [psibase::DbId::Native, psibase::DbId::Service] {
        let mut key = Vec::new();
        while let Some(row) = database.kv_greater_equal_raw(db, &key, 0).unwrap() {
            key = row.key.clone();
            key.push(0);
            state.insert((state_delta::number_of(db).unwrap(), row.key), row.value);
        }
    }
    state
}

/// A node: a store, a fork database, state deltas kept as files.
struct Node {
    shared: SharedDatabase,
    system_context: Rc<SystemContext>,
    db: ForkDb,
    /// The last field: the folder is removed when the database in it has
    /// been closed (a close writes into it, and would leave it behind).
    scratch: Scratch,
}

fn context(scratch: &Scratch, mode: OpenMode) -> (SharedDatabase, Rc<SystemContext>) {
    let shared = SharedDatabase::open(
        &scratch.join("node"),
        &DatabaseConfig::with_sizes(1 << 28),
        mode,
    )
    .unwrap();
    let system_context = Rc::new(SystemContext::new(
        shared.clone(),
        WasmCache::new(16, None).unwrap(),
    ));
    let deltas = StateDeltas::new(
        shared.share(),
        Some(state_deltas::directory_of(&shared.directory())),
    )
    .unwrap();
    *system_context.state_deltas.borrow_mut() = Some(Rc::new(deltas));
    (shared, system_context)
}

impl Node {
    fn new(name: &str) -> Node {
        let scratch = Scratch::new(name);
        let (shared, system_context) = context(&scratch, OpenMode::CreateNew);
        let mut db = ForkDb::new(system_context.clone()).unwrap();
        db.set_term(1);
        Node {
            scratch,
            shared,
            system_context,
            db,
        }
    }
    fn deltas(&self) -> Rc<StateDeltas> {
        self.system_context.state_deltas.borrow().clone().unwrap()
    }
    fn head(&self) -> Checksum256 {
        *self.db.get_head_state().block_id()
    }
    fn state(&self) -> State {
        state_of(&self.shared, &self.db.get_head_revision())
    }
    /// Produces the next block with these transactions. A transaction
    /// whose script fails is not in the block.
    fn produce(&mut self, transactions: Vec<SignedTransaction>) -> SignedBlock {
        let head = self.db.get_head_state().block_num();
        let producer: AccountNumber = "prod".parse().unwrap();
        self.db
            .start_block(time(head), producer, 1, if head < 2 { 0 } else { head })
            .unwrap();
        if head < 2 {
            let bc = self.db.get_block_context().unwrap().clone();
            let (trace, result) = bc.push_transaction(genesis(), true, true);
            result.unwrap_or_else(|e| panic!("genesis: {e}\n{trace}"));
        }
        for transaction in transactions {
            let _ = self.db.push_transaction(transaction);
        }
        let state = self.db.finish_block().expect("a block");
        let stored = self.db.get(state.block_id()).unwrap().expect("the block");
        (*stored.block).clone()
    }
    /// Takes a block from another node and makes it the head.
    fn receive(&mut self, block: &SignedBlock) -> Result<(), String> {
        self.db
            .insert_block(block.clone())
            .map_err(|e| e.to_string())?;
        self.db
            .async_switch_fork(&mut |_, _| Ok(()))
            .map_err(|e| e.to_string())?;
        if self.head() == psibase::block_id(&block.block.header) {
            Ok(())
        } else {
            Err("the block did not become the head".to_string())
        }
    }
}

/// The records of a delta by key, for one database: `put`, `remove` or
/// `part`.
fn kinds(bytes: &[u8], database: u32) -> BTreeMap<Vec<u8>, &'static str> {
    let mut reader = Reader::new(bytes).unwrap();
    let mut out = BTreeMap::new();
    while let Some(record) = reader.next().unwrap() {
        let (db, key, kind) = match record {
            Record::Put { database, key, .. } => (database, key, "put"),
            Record::Remove { database, key } => (database, key, "remove"),
            Record::Part { database, key, .. } => (database, key, "part"),
        };
        if db == database {
            out.insert(key.to_vec(), kind);
        }
    }
    out
}

fn big_key(i: u32) -> Vec<u8> {
    format!("big{i:02}").into_bytes()
}

/// The blocks of the chain these tests use, after the genesis block: what
/// each one's transactions do.
fn workload() -> Vec<Vec<SignedTransaction>> {
    let balance = |n: u64| {
        let mut row = vec![0x11u8; 40];
        row[8..16].copy_from_slice(&n.to_le_bytes());
        row
    };
    vec![
        // block 3: rows that were not there; over 2 MiB of them, so the
        // delta's file is a tree
        vec![
            script(
                1,
                &[
                    Op::Put(b"alice", balance(1000)),
                    Op::Put(b"bob", balance(5)),
                    Op::Put(b"carol", b"c".to_vec()),
                ],
            ),
            script(
                2,
                &(0..22)
                    .map(|i| Op::Fill(big_key(i), 100_000, i as u8 + 1))
                    .collect::<Vec<_>>(),
            ),
        ],
        // block 4
        vec![
            // a transfer: two balances change, the rows keep their length
            script(
                3,
                &[
                    Op::Put(b"alice", balance(990)),
                    Op::Put(b"bob", balance(15)),
                ],
            ),
            // another length; a removal; a removal of a row that is not there
            script(
                4,
                &[
                    Op::Put(b"carol", b"carol has more to say".to_vec()),
                    Op::Remove(b"big21"),
                    Op::Remove(b"nobody"),
                ],
            ),
            // made and removed within the block
            script(5, &[Op::Put(b"brief", b"here".to_vec())]),
            script(6, &[Op::Remove(b"brief")]),
            // a transaction that fails after it wrote: nothing of it is in the delta
            script(
                7,
                &[
                    Op::Put(b"alice", balance(0)),
                    Op::Put(b"failed", b"x".to_vec()),
                    Op::Fail,
                ],
            ),
            // written with the value it had; one byte of a large row
            script(
                8,
                &[
                    Op::Fill(big_key(0), 100_000, 1),
                    Op::Fill(big_key(1), 100_000, 2),
                ],
            ),
            // a row written by two transactions: the last stands
            script(9, &[Op::Put(b"alice", balance(980))]),
        ],
        // block 5: changed and restored within the block
        vec![
            script(10, &[Op::Put(b"bob", balance(1))]),
            script(11, &[Op::Put(b"bob", balance(15))]),
        ],
        // block 6: no transaction but the block's own
        vec![],
        // block 7
        vec![script(
            12,
            &[
                Op::Put(b"dave", balance(7)),
                Op::Put(b"alice", balance(973)),
            ],
        )],
    ]
}

struct Produced {
    node: Node,
    blocks: Vec<SignedBlock>,
    /// The state after each block.
    states: Vec<State>,
}

fn produced(name: &str) -> Produced {
    let mut node = Node::new(name);
    let mut blocks = vec![node.produce(Vec::new())];
    let mut states = vec![node.state()];
    for transactions in workload() {
        blocks.push(node.produce(transactions));
        states.push(node.state());
    }
    Produced {
        node,
        blocks,
        states,
    }
}

fn id_of(block: &SignedBlock) -> Checksum256 {
    psibase::block_id(&block.block.header)
}

#[test]
fn every_header_names_the_delta_of_the_block_before_and_a_validating_node_agrees() {
    let Produced {
        node: producer,
        blocks,
        states,
    } = produced("producer");
    let deltas = producer.deltas();
    assert_eq!(blocks[0].block.header.blockNum, 2);
    assert_eq!(
        blocks[0].block.header.previousDelta, None,
        "the first block has no block before it"
    );
    let mut named = Vec::new();
    for pair in blocks.windows(2) {
        let reference = deltas.reference(&id_of(&pair[0])).unwrap();
        assert_eq!(
            pair[1].block.header.previousDelta,
            Some(reference),
            "block {}",
            pair[1].block.header.blockNum
        );
        let bytes = deltas.bytes(&id_of(&pair[0])).unwrap().expect("the file");
        assert_eq!(state_delta::reference(&bytes), reference);
        named.push((reference, bytes));
    }
    // what the deltas hold
    let delta_of = |num: u32| &named[num as usize - 2].1;
    // (genesis and block 3 make rows only)
    assert!(
        named[1].0.size > 2 << 20,
        "block 3's delta is a file of three blocks: {}",
        named[1].0.size
    );
    assert!(kinds(delta_of(3), 1).values().all(|kind| *kind == "put"));
    let service = kinds(delta_of(4), 1);
    let kind = |key: &[u8]| service.get(key).copied();
    assert_eq!(kind(b"alice"), Some("part"));
    assert_eq!(kind(b"bob"), Some("part"));
    assert_eq!(kind(b"carol"), Some("put"), "another length");
    assert_eq!(kind(b"big21"), Some("remove"));
    assert_eq!(
        kind(b"nobody"),
        Some("remove"),
        "a removal of a row that was not there is a record"
    );
    assert_eq!(
        kind(b"brief"),
        Some("remove"),
        "made and removed within the block"
    );
    assert_eq!(
        kind(b"failed"),
        None,
        "a transaction that failed has no record"
    );
    assert_eq!(
        kind(b"big00"),
        Some("part"),
        "written with the value it had"
    );
    assert_eq!(kind(b"big01"), Some("part"));
    assert_eq!(service.len(), 8);
    assert_eq!(
        states[2].get(&(1, b"alice".to_vec())).unwrap()[8],
        980u64.to_le_bytes()[0]
    );
    assert!(
        named[2].0.size < 1000,
        "block 4 rewrote 200 kB of rows that did not change: {}",
        named[2].0.size
    );
    assert_eq!(
        kinds(delta_of(5), 1),
        BTreeMap::from([(b"bob".to_vec(), "part")]),
        "changed and restored: a record"
    );
    assert!(kinds(delta_of(6), 1).is_empty());
    // every block writes the status row, and it keeps its length from block 4 on
    assert!(!kinds(delta_of(6), 0).is_empty());

    // A second node runs the blocks: it makes the same deltas, which is
    // what lets it accept each next header.
    let mut validator = Node::new("validator");
    let last = blocks.len() - 1;
    for block in &blocks[..last] {
        validator
            .receive(block)
            .unwrap_or_else(|e| panic!("block {}: {e}", block.block.header.blockNum));
    }
    for (block, (reference, bytes)) in blocks.iter().zip(&named) {
        assert_eq!(
            validator.deltas().reference(&id_of(block)).unwrap(),
            *reference
        );
        assert_eq!(
            validator.deltas().bytes(&id_of(block)).unwrap().as_ref(),
            Some(bytes)
        );
    }
    assert_eq!(validator.state(), states[last - 1]);

    // A header that names another delta is refused: another id, another
    // size, none at all.
    let good = blocks[last].block.header.previousDelta.unwrap();
    let mut other_id = good;
    other_id.id[31] ^= 1;
    let other_size = StateDeltaRef {
        size: good.size + 1,
        ..good
    };
    for wrong in [Some(other_id), Some(other_size), None] {
        let mut block = blocks[last].clone();
        block.block.header.previousDelta = wrong;
        let prev = validator.db.get_head_state().clone();
        let failure = execute_block(
            &validator.system_context,
            validator.db.writer(),
            &prev,
            &block,
        )
        .err()
        .expect("the block is refused");
        let text = failure.error.to_string();
        assert!(
            text.contains("as the state delta of the block before it"),
            "{text}"
        );
        assert!(validator.receive(&block).is_err());
    }
    assert_eq!(validator.head(), id_of(&blocks[last - 1]));
    // the block as it was made is accepted
    validator.receive(&blocks[last]).unwrap();
    assert_eq!(validator.state(), states[last]);

    // what the workload cost
    let totals = deltas.totals();
    eprintln!("block  transactions  block bytes  delta bytes  put remove part");
    for (i, block) in blocks.iter().enumerate() {
        let size = psio::to_pssz(block).len();
        let delta = match named.get(i) {
            Some((reference, bytes)) => {
                let mut counts = [0; 3];
                for db in [0, 1] {
                    for kind in kinds(bytes, db).values() {
                        counts[["put", "remove", "part"]
                            .iter()
                            .position(|k| k == kind)
                            .unwrap()] += 1;
                    }
                }
                format!(
                    "{:>11}  {:>3} {:>6} {:>4}",
                    reference.size, counts[0], counts[1], counts[2]
                )
            }
            None => "(not asked for: no block after it)".to_string(),
        };
        eprintln!(
            "{:>5}  {:>12}  {:>11}  {delta}",
            block.block.header.blockNum,
            block.block.transactions.len(),
            size
        );
    }
    eprintln!(
        "delta thread: {:?} for {} blocks; the executing thread waited {:?} in all for an id",
        totals.thread_time, totals.blocks, totals.waited
    );
}

/// Section 6 of the definition: what a producer that was killed between
/// publishing its head and the delta thread's write of the file finds, and
/// does.
#[test]
fn a_producer_whose_heads_delta_has_no_file_makes_it_again_at_start() {
    let Produced { node, blocks, .. } = produced("restart");
    let head = id_of(blocks.last().unwrap());
    let bytes = node.deltas().bytes(&head).unwrap().expect("the file");
    // The window a kill can fall in: the head is a block this node
    // produced and no block was started after it. Closing it waited for
    // nothing, so its entry has no reference of its delta yet; the block
    // before it has one, written when the head was started.
    let writer = node.shared.create_writer();
    assert_eq!(
        node.shared.get_delta_reference(&writer, &head).unwrap(),
        None
    );
    let before = id_of(&blocks[blocks.len() - 2]);
    assert_eq!(
        node.shared.get_delta_reference(&writer, &before).unwrap(),
        blocks.last().unwrap().block.header.previousDelta
    );
    drop(writer);
    let Node {
        scratch,
        shared,
        system_context,
        db,
    } = node;
    let directory = state_deltas::directory_of(&shared.directory());
    // (no clean stop: nothing is written for the head here)
    drop(db);
    drop(system_context);
    drop(shared);
    let file = directory.join(format!("{}.delta", psio::hex::to_hex(&head)));
    std::fs::remove_file(&file).unwrap();

    let (shared, system_context) = context(&scratch, OpenMode::Resize);
    let mut db = ForkDb::new(system_context.clone()).unwrap();
    db.set_term(1);
    assert_eq!(*db.get_head_state().block_id(), head);
    assert_eq!(
        std::fs::read(&file).unwrap(),
        bytes,
        "the delta made again is the delta"
    );
    // The head was run again on the state kept beside it: the reference
    // is in its entry now
    assert_eq!(
        shared
            .get_delta_reference(&shared.create_writer(), &head)
            .unwrap(),
        Some(state_delta::reference(&bytes))
    );
    let mut node = Node {
        scratch,
        shared,
        system_context,
        db,
    };
    let state = node.state();
    let next = node.produce(Vec::new());
    assert_eq!(next.block.header.previous, head);
    assert_eq!(
        next.block.header.previousDelta,
        Some(state_delta::reference(&bytes))
    );
    // the run that made it again left nothing else
    assert_eq!(
        blocks.last().unwrap().block.header.blockNum + 1,
        next.block.header.blockNum
    );
    let _ = state;

    // A head that the node did not produce on a state it kept: nothing to
    // make it from. (The node says so and goes on; it cannot name the
    // delta.)
    let head = id_of(&next);
    let _ = node.deltas().bytes(&head).unwrap().expect("the file");
    let Node {
        scratch,
        shared,
        system_context,
        db,
    } = node;
    drop(db);
    drop(system_context);
    drop(shared);
    let (shared, system_context) = context(&scratch, OpenMode::Resize);
    let db = ForkDb::new(system_context.clone()).unwrap();
    assert_eq!(
        *db.get_head_state().block_id(),
        head,
        "a head with its file: nothing is run"
    );
    drop(db);
    drop(system_context);
    drop(shared);
}

#[test]
fn a_producer_replays_its_head_after_pruning_the_parent() {
    use psinode_native::index_threads::{IndexThreads, Spawn};

    fn enable_indexes(sc: &SystemContext) {
        let shared = sc.shared_database.clone();
        let spawn = Spawn::Inline(Box::new(move |metered| {
            let cache = if metered {
                WasmCache::metered(16, None)?
            } else {
                WasmCache::new(16, None)?
            };
            Ok(SystemContext::new(shared.clone(), cache))
        }));
        *sc.index_threads.borrow_mut() = Some(Rc::new(IndexThreads::new(spawn)));
    }

    for missing_file in [false, true] {
        let mut node = Node::new("pruned-parent");
        node.produce(Vec::new());
        let producer = "prod".parse().unwrap();
        node.db.start_block(time(2), producer, 1, 2).unwrap();
        // Seed a failed event in the parent. Its expiry in the head must
        // produce the same removal when the head is replayed.
        let row = psibase::FailedIndexEventRow {
            blockNum: 3,
            blockTime: time(2),
            eventNum: 0,
            service: "idxfail".parse().unwrap(),
            emitter: psibase::TRANSACTION_SERVICE,
            key: vec![],
            value: None,
            gas: 1,
        };
        let db = psibase::DbId::Events1;
        node.db
            .get_block_context()
            .unwrap()
            .db
            .kv_put(db, &row.key(), &row)
            .unwrap();
        node.db.finish_block().unwrap();
        let parent = node.head();
        enable_indexes(&node.system_context);
        node.db.start_block(time(3603), producer, 1, 3).unwrap();
        let height = node.db.finish_block().unwrap().block_num();
        let head = node.head();
        let bytes = node.deltas().bytes(&head).unwrap().unwrap();
        assert_eq!(
            kinds(&bytes, state_delta::number_of(db).unwrap()).get(&psio::to_key(&row.key())),
            Some(&"remove")
        );
        let reference = state_delta::reference(&bytes);
        let file = delta_file(&node, &head);
        node.db.commit(height).unwrap();
        node.db.gc().unwrap();
        {
            let writer = node.shared.create_writer();
            assert!(node
                .shared
                .get_revision(&writer, &parent)
                .unwrap()
                .is_none());
            assert!(node
                .shared
                .get_delta_reference(&writer, &parent)
                .unwrap()
                .is_none());
            assert_eq!(
                node.shared.get_delta_reference(&writer, &head).unwrap(),
                None
            );
            if missing_file {
                assert!(node
                    .shared
                    .set_delta_reference(&writer, &head, &reference)
                    .unwrap());
            }
        }
        let Node {
            scratch,
            shared,
            system_context,
            db,
        } = node;
        drop(db);
        drop(system_context);
        drop(shared);
        if missing_file {
            std::fs::remove_file(&file).unwrap();
        }
        let (shared, sc) = context(&scratch, OpenMode::Resize);
        enable_indexes(&sc);
        let db = ForkDb::new(sc).unwrap();
        assert_eq!(*db.get_head_state().block_id(), head);
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
        assert_eq!(
            shared
                .get_delta_reference(&shared.create_writer(), &head)
                .unwrap(),
            Some(reference)
        );
    }
}

/// `block` with a header that names another delta of the block before:
/// what a producer that lies would send.
/// `doc/consensus/vectors/state-deltas.json`, `refusedWhenApplied`: a
/// delta with a record of database 2 (`events0`) is refused by a node
/// that applies it, at that record, whatever kind the record is and
/// whatever else the delta holds. What was written before the record is
/// in a session that is abandoned: the store is as it was.
#[test]
fn a_delta_with_events0_is_refused_when_applied() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../doc/consensus/vectors/state-deltas.json"
    );
    let file: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let unhex = |text: &str| psio::hex::from_hex(text).unwrap();
    let mut node = Node::new("events0-refused");
    node.produce(Vec::new());
    let before = node.state();
    let cases = file["refusedWhenApplied"].as_array().unwrap();
    assert!(cases.len() >= 4);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let bytes = unhex(case["delta"].as_str().unwrap());
        let writer = node.shared.create_writer();
        let database = Database::new(node.shared.clone(), node.shared.get_head());
        let session = database.start_write(writer.clone()).unwrap();
        // (a part record needs its row: the refusal comes before the row is looked for)
        let error = state_deltas::apply(&database, &bytes)
            .map(|_| ())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("state delta: database 2 (events0) is in the delta and is no part of the chain's state"),
            "{name}: {error}"
        );
        drop(session);
        assert_eq!(node.state(), before, "{name}: nothing of the delta is kept");
    }
    // The cases a node applies hold no such record, and a delta of the
    // databases beside it is applied.
    let accepted = file["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == "put: a row that was not there")
        .unwrap();
    let writer = node.shared.create_writer();
    let database = Database::new(node.shared.clone(), node.shared.get_head());
    let _session = database.start_write(writer.clone()).unwrap();
    assert_eq!(
        state_deltas::apply(&database, &unhex(accepted["delta"].as_str().unwrap()))
            .unwrap()
            .records,
        [1, 0, 0]
    );
}

/// A node that is dropped with a block open (its thread panicked in the
/// middle of one) ends: the delta thread does not wait for the rest of a
/// block that will not come while the drop waits for the thread.
#[test]
fn a_node_dropped_with_a_block_open_does_not_wait_for_the_blocks_delta() {
    let (done, ended) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut node = Node::new("open-block-drop");
        node.produce(vec![]);
        node.produce(vec![script(1, &[Op::Put(b"a", b"1".to_vec())])]);
        let head = node.db.get_head_state().block_num();
        node.db
            .start_block(time(head), "prod".parse().unwrap(), 1, head)
            .unwrap();
        let _ = node
            .db
            .push_transaction(script(2, &[Op::Put(b"b", b"2".to_vec())]));
        drop(node);
        let _ = done.send(());
    });
    ended
        .recv_timeout(std::time::Duration::from_secs(60))
        .expect("the node was dropped within 60 s, with a block open");
}

fn lying(block: &SignedBlock) -> SignedBlock {
    let mut lying = block.clone();
    let mut named = lying
        .block
        .header
        .previousDelta
        .expect("a header with the member");
    named.id[0] ^= 1;
    lying.block.header.previousDelta = Some(named);
    lying
}

/// Opens the node's directory again, as a start of the node does.
fn reopened(node: Node) -> Node {
    let Node {
        scratch,
        shared,
        system_context,
        db,
    } = node;
    drop(db);
    drop(system_context);
    drop(shared);
    let (shared, system_context) = context(&scratch, OpenMode::Resize);
    let mut db = ForkDb::new(system_context.clone()).unwrap();
    db.set_term(1);
    Node {
        scratch,
        shared,
        system_context,
        db,
    }
}

fn delta_file(node: &Node, id: &Checksum256) -> std::path::PathBuf {
    state_deltas::directory_of(&node.shared.directory())
        .join(format!("{}.delta", psio::hex::to_hex(id)))
}

/// What names the delta of a block is a part of the block's entry in the
/// store, not a property of the delta's file. A node whose file of its
/// head's delta is gone still holds the next header to it, and still
/// names it in the block it produces: no check is skipped.
#[test]
fn a_node_whose_delta_file_is_gone_still_checks_and_still_produces() {
    let Produced {
        node: producer,
        blocks,
        ..
    } = produced("no-file-producer");
    let mut validator = Node::new("no-file-validator");
    for block in &blocks[..3] {
        validator.receive(block).unwrap();
    }
    let head = id_of(&blocks[2]);
    let expected = blocks[3].block.header.previousDelta.unwrap();
    assert_eq!(
        validator
            .shared
            .get_delta_reference(&validator.shared.create_writer(), &head)
            .unwrap(),
        Some(expected)
    );
    // The file goes, and the node starts again
    std::fs::remove_file(delta_file(&validator, &head)).unwrap();
    let mut validator = reopened(validator);
    assert_eq!(validator.head(), head);
    assert!(!validator.deltas().has(&head).unwrap());
    assert_eq!(
        validator.deltas().made(&head).unwrap(),
        None,
        "this process did not run the block"
    );

    // A header that names another delta of the head is refused
    let wrong = lying(&blocks[3]);
    assert!(validator.receive(&wrong).is_err());
    let (id, error) = validator.db.last_rejected.clone().expect("refused");
    assert_eq!(id, id_of(&wrong));
    assert!(
        error.contains("the header of block 5 names ")
            && error.contains("as the state delta of the block before it"),
        "{error}"
    );
    assert_eq!(validator.head(), head);
    // and the block that names it is run
    for block in &blocks[3..] {
        validator.receive(block).unwrap();
    }
    assert_eq!(validator.state(), producer.state());

    // The same node produces on a head whose file is gone: a head it was
    // given, so there is no state before it to make the delta from
    let head = id_of(blocks.last().unwrap());
    let reference = producer.deltas().reference(&head).unwrap();
    std::fs::remove_file(delta_file(&validator, &head)).unwrap();
    let mut validator = reopened(validator);
    assert!(!validator.deltas().has(&head).unwrap());
    let next = validator.produce(Vec::new());
    assert_eq!(next.block.header.previous, head);
    assert_eq!(next.block.header.previousDelta, Some(reference));
    // The producer takes that block: it names the delta as the producer made it
    let mut producer = producer;
    producer.receive(&next).unwrap();
}

/// A store as a snapshot of the state after `blocks[at]` leaves it: the
/// rows of the state, the head, and in the head's entry what names the
/// head's delta (`named`: what the snapshot's signed checksum carried),
/// written in the publication that makes it the head. No block, no
/// delta file, no state before the head. (Both ways of loading a
/// snapshot end with this publication: `ForkDb::apply_snapshot`,
/// `load_snapshot`. Their own checks are held by the node's tests on
/// real nodes.)
fn from_snapshot(name: &str, producer: &Produced, at: usize, named: Option<StateDeltaRef>) -> Node {
    let scratch = Scratch::new(name);
    {
        let shared = SharedDatabase::open(
            &scratch.join("node"),
            &DatabaseConfig::with_sizes(1 << 28),
            OpenMode::CreateNew,
        )
        .unwrap();
        let system_context = Rc::new(SystemContext::new(
            shared.clone(),
            WasmCache::new(16, None).unwrap(),
        ));
        let writer = shared.create_writer();
        let database = Database::new(shared.clone(), shared.get_head());
        let session = database.start_write(writer.clone()).unwrap();
        for ((db, key), value) in &producer.states[at] {
            database
                .kv_put_raw(state_delta::database_of(*db).unwrap(), key, value)
                .unwrap();
        }
        let status: psibase::StatusRow = database
            .kv_get(psibase::StatusRow::DB, &psibase::status_key())
            .unwrap()
            .unwrap();
        let head = status.head.unwrap();
        assert_eq!(head.blockId, id_of(&producer.blocks[at]));
        let revision = session.write_revision(&head.blockId).unwrap();
        match &named {
            Some(named) => shared
                .set_head_with_delta(&writer, revision, named)
                .unwrap(),
            None => shared.set_head(&writer, revision).unwrap(),
        }
        state_deltas::finish_join(&system_context, &writer, &head).unwrap();
    }
    let (shared, system_context) = context(&scratch, OpenMode::ReadWrite);
    let mut db = ForkDb::new(system_context.clone()).unwrap();
    db.set_term(1);
    Node {
        scratch,
        shared,
        system_context,
        db,
    }
}

/// `freshChain` of `doc/consensus/vectors/delta-attest-rules.json`: what
/// the first blocks of a chain leave of attesting delta sets in `native`
/// (tables 25 and 26), with what each block's rules read. The chain's
/// first block leaves a change of the producers pending, so its third
/// block writes the row of table 26 (C9): a node that does not write it
/// makes another delta for that block and refuses the next one.
#[test]
fn the_rows_of_attesting_on_a_fresh_chain() {
    use psinode_native::delta_attest::{self as attest, Rows};
    struct Native<'a>(&'a State, u32);
    impl Rows for Native<'_> {
        fn get(&self, key: &[u8]) -> psinode_native::error::Result<Option<Vec<u8>>> {
            Ok(self.0.get(&(self.1, key.to_vec())).cloned())
        }
        fn put(&self, _: &[u8], _: &[u8]) -> psinode_native::error::Result<()> {
            unreachable!()
        }
        fn remove(&self, _: &[u8]) -> psinode_native::error::Result<()> {
            unreachable!()
        }
        fn at_or_after(
            &self,
            key: &[u8],
            prefix: usize,
        ) -> psinode_native::error::Result<Option<(Vec<u8>, Vec<u8>)>> {
            Ok(self
                .0
                .range((self.1, key.to_vec())..)
                .next()
                .filter(|((db, found), _)| {
                    *db == self.1 && found.len() >= prefix && found[..prefix] == key[..prefix]
                })
                .map(|((_, k), v)| (k.clone(), v.clone())))
        }
    }
    let made = produced("attest-fresh");
    let native = state_delta::number_of(psibase::DbId::Native).unwrap();
    let hex = |bytes: &[u8]| psio::hex::to_hex(bytes).to_lowercase();
    let pending = |state: &State| -> bool {
        let row = state
            .get(&(native, psio::to_key(&psibase::status_key())))
            .expect("the status row");
        psio::from_pssz::<psibase::StatusRow>(row)
            .unwrap()
            .consensus
            .next
            .is_some()
    };
    let mut blocks = Vec::new();
    for (i, (block, state)) in made.blocks.iter().zip(&made.states).enumerate().take(5) {
        let rows = Native(state, native);
        let header = &block.block.header;
        let set = |set: &Option<psibase::DeltaSetRef>| match set {
            Some(set) => serde_json::json!({"through": set.through, "id": hex(&set.id)}),
            None => serde_json::Value::Null,
        };
        let attest_row = rows.get(&psio::to_key(&psibase::delta_attest_key())).unwrap().map(|_| {
            let row = attest::state(&rows).unwrap();
            serde_json::json!({
                "revealed": set(&row.revealed), "revealedAt": row.revealedAt,
                "attested": set(&row.attested), "attestedAt": row.attestedAt,
                "changes": row.changes.iter().map(|c| vec![c.first, c.last]).collect::<Vec<_>>(),
            })
        });
        let commits: Vec<serde_json::Value> = attest::commits(&rows)
            .unwrap()
            .iter()
            .map(|c| serde_json::json!({"producer": c.producer.to_string(), "through": c.through, "commit": hex(&c.commit)}))
            .collect();
        blocks.push(serde_json::json!({
            "block": {
                "num": header.blockNum,
                // (what the rules read: the commitNum the node starts the
                // block with, which with one producer is the block before;
                // the header then says the block itself)
                "irreversible": if header.blockNum == 2 { 0 } else { header.blockNum - 1 },
                "commitNumInTheHeader": header.commitNum,
                "previousWithinChange": i > 0 && pending(&made.states[i - 1]),
                "deltaCommits": block.block.deltaCommits.as_ref().map(|c| c.len()),
                "deltaSet": set(&header.deltaSet),
            },
            "leavesAChangePending": pending(state),
            "after": {"commits": commits, "attest": attest_row},
        }));
    }
    let node = serde_json::Value::Array(blocks);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../doc/consensus/vectors/delta-attest-rules.json");
    let file: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("delta-attest-rules.json"))
            .unwrap();
    assert_eq!(
        file["freshChain"],
        node,
        "the node has:\n{}",
        serde_json::to_string(&node).unwrap()
    );
}

/// `doc/consensus/vectors/state-delta-reference.json`: the keys of the
/// fork database of a store as a snapshot load leaves it, with the bytes
/// of the head's key and of the reference of the head's delta
/// (`01 <block id> 21`), and what such a store does not have.
/// `PSIBASE_WRITE_STATE_DELTA_VECTORS=1` writes the file.
fn held_to_the_reference_vectors(made: &Produced, loaded: &Node, at: usize) {
    let hex = |bytes: &[u8]| psio::hex::to_hex(bytes).to_lowercase();
    let head = id_of(&made.blocks[at]);
    let named = made.blocks[at + 1].block.header.previousDelta.unwrap();
    let part_name = |key: &[u8]| -> &'static str {
        match (key[0], key.last().copied().unwrap()) {
            (0x00, _) => "the head: the id of the head block",
            (0x01, 0x00) => "the block's entry, part 00: the light state (a tree)",
            (0x01, 0x01) => "the block's entry, part 01: the objective state (a tree)",
            (0x01, 0x10) => "the block's entry, part 10: events0 (a tree)",
            (0x01, 0x11) => "the block's entry, part 11: events1 (a tree)",
            (0x01, 0x12) => "the block's entry, part 12: events2 (a tree)",
            (0x01, 0x13) => "the block's entry, part 13: events3 (a tree)",
            (0x01, 0x21) => "the block's entry, part 21: the reference of the block's state delta, the id then the size as a little-endian u64",
            (0xff, _) => "the store's format: ff and the text psibase-storage-format; the value is the identity string of the store and a line feed",
            other => panic!("a key the layout does not have: {other:?}"),
        }
    };
    let keys_of = |node: &Node| -> Vec<(Vec<u8>, Option<Vec<u8>>)> {
        let writer = node.shared.create_writer();
        node.shared.fork_database_keys(&writer).unwrap()
    };
    let entries = |keys: &[(Vec<u8>, Option<Vec<u8>>)]| -> String {
        keys.iter()
            .map(|(key, value)| {
                format!(
                    "    {{\"key\": \"{}\", \"value\": {}, \"is\": \"{}\"}}",
                    hex(key),
                    value
                        .as_ref()
                        .map_or("\"tree\"".to_string(), |value| format!(
                            "\"{}\"",
                            hex(value)
                        )),
                    part_name(key)
                )
            })
            .collect::<Vec<_>>()
            .join(",\n")
    };
    let loaded_keys = keys_of(loaded);
    // The node that produced the chain, for the same block: the entry of
    // a block a node ran has the same parts and the same reference.
    let of_head: Vec<_> = keys_of(&made.node)
        .into_iter()
        .filter(|(key, _)| key.len() == 34 && key[1..33] == head)
        .collect();

    // What the layout says, whatever the file says
    let mut reference = named.id.to_vec();
    reference.extend_from_slice(&named.size.to_le_bytes());
    let part = |byte: u8| {
        let mut key = vec![0x01];
        key.extend_from_slice(&head);
        key.push(byte);
        key
    };
    assert_eq!(
        loaded_keys,
        vec![
            (vec![0x00], Some(head.to_vec())),
            (part(0x00), None),
            (part(0x01), None),
            (part(0x10), None),
            (part(0x21), Some(reference.clone())),
            (b"\xffpsibase-storage-format".to_vec(), Some(b"psibase.psitri.big.manifest.v2\n".to_vec())),
        ],
        "the fork database after a snapshot load: the head, the head's entry with its reference, the store's format"
    );
    assert_eq!(
        of_head,
        loaded_keys[1..5].to_vec(),
        "the same entry on the node that ran the block"
    );
    // What is absent after a load: every other block's entry, the state
    // before the head (keys 02), any file of a delta, any block.
    let directory = state_deltas::directory_of(&loaded.shared.directory());
    let files = std::fs::read_dir(&directory)
        .map(|entries| entries.count())
        .unwrap_or(0);
    assert_eq!(files, 0, "no delta file");
    let database = Database::new(loaded.shared.clone(), loaded.shared.get_head());
    let session = database.start_read().unwrap();
    let head_num = psibase::get_block_num(&head);
    for num in 2..=head_num {
        assert!(
            database
                .kv_get_raw(psibase::DbId::BlockLog, &psio::to_key(&num))
                .unwrap()
                .is_none(),
            "no block {num}"
        );
    }
    drop(session);
    {
        // (the node that ran the blocks has those rows under the same keys)
        let database = Database::new(made.node.shared.clone(), made.node.shared.get_head());
        let _session = database.start_read().unwrap();
        assert!(database
            .kv_get_raw(psibase::DbId::BlockLog, &psio::to_key(&head_num))
            .unwrap()
            .is_some());
    }

    let text = format!(
        "{{\n  \"definition\": \"doc/consensus/state-deltas.md, sections 6 and 6a; the keys are rust/node/psinode-storage/src/layout.rs\",\n  \"note\": \"bytes are lower-case hex. The fork database is the tree under top root 0 of a node's store. forkDatabase is every key of it, in key order, for a store as a snapshot load of block {head_num} leaves it: a value is bytes, or the word tree where a tree is linked. sameOnANodeThatRanTheBlock is every key of that block's entry on the node that produced the chain (which has entries of other blocks too). The store is not consensus; what the reference says is (section 6a).\",\n  \"head\": \"{}\",\n  \"headDelta\": {{\"id\": \"{}\", \"size\": {}}},\n  \"referenceKey\": \"{}\",\n  \"referenceValue\": \"{}\",\n  \"forkDatabase\": [\n{}\n  ],\n  \"sameOnANodeThatRanTheBlock\": [\n{}\n  ],\n  \"absentAfterASnapshotLoad\": [\n    \"an entry of any other block (keys 01 <another id> <part>)\",\n    \"the state before the head (keys 02 <part>): only a node that produced its head keeps it\",\n    \"part 20 of any entry: reserved, never written\",\n    \"a file of any delta (state-deltas/<block id>.delta): a peer has the bytes\",\n    \"a row of the block log for block {head_num} or any block below it\"\n  ]\n}}\n",
        hex(&head),
        hex(&named.id),
        named.size,
        hex(&part(0x21)),
        hex(&reference),
        entries(&loaded_keys),
        entries(&of_head),
    );
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../doc/consensus/vectors/state-delta-reference.json"
    );
    if std::env::var_os("PSIBASE_WRITE_STATE_DELTA_VECTORS").is_some() {
        std::fs::write(path, &text).unwrap();
    }
    let recorded =
        std::fs::read_to_string(path).expect("doc/consensus/vectors/state-delta-reference.json");
    assert!(recorded == text, "doc/consensus/vectors/state-delta-reference.json is not what the node does (PSIBASE_WRITE_STATE_DELTA_VECTORS=1 writes it)");
}

/// A node whose state came from a snapshot of block N - 1 holds block N
/// to the delta the snapshot named, like any other node: a header N that
/// names another one is refused, and nothing of it is taken.
#[test]
fn a_node_loaded_from_a_snapshot_refuses_a_block_that_names_another_delta() {
    let made = produced("snapshot-source");
    let at = 3;
    let named = made.blocks[at + 1].block.header.previousDelta;
    let mut loaded = from_snapshot("snapshot-loaded", &made, at, named);
    let head = id_of(&made.blocks[at]);
    assert_eq!(loaded.head(), head);
    assert_eq!(loaded.state(), made.states[at]);
    assert!(
        !loaded.deltas().has(&head).unwrap(),
        "no bytes of the head's delta"
    );

    held_to_the_reference_vectors(&made, &loaded, at);

    let wrong = lying(&made.blocks[at + 1]);
    assert!(loaded.receive(&wrong).is_err());
    let (id, error) = loaded.db.last_rejected.clone().expect("refused");
    assert_eq!(id, id_of(&wrong));
    assert!(
        error.contains("the header of block 6 names ")
            && error.contains("as the state delta of the block before it, and this node made ")
            && error.contains(" for block 5"),
        "{error}"
    );
    assert_eq!(loaded.head(), head);
    assert_eq!(loaded.state(), made.states[at]);
    // The block that names it is run, and every block after it
    for (block, state) in made.blocks[at + 1..].iter().zip(&made.states[at + 1..]) {
        loaded.receive(block).unwrap();
        assert_eq!(loaded.state(), *state);
    }
    // through a restart too
    let loaded = reopened(loaded);
    assert_eq!(loaded.state(), *made.states.last().unwrap());

    // A snapshot whose word for the delta is wrong: the block the
    // producers made is refused. Nothing is taken on a header's word.
    let mut other = named.unwrap();
    other.size += 1;
    let mut misled = from_snapshot("snapshot-misled", &made, at, Some(other));
    assert!(misled.receive(&made.blocks[at + 1]).is_err());
    let (_, error) = misled.db.last_rejected.clone().expect("refused");
    assert!(
        error.contains("the header of block 6 names ")
            && error.contains("as the state delta of the block before it"),
        "{error}"
    );

    // A store with a head and no reference of its delta (no load leaves
    // one: a snapshot without the member is refused): the next block is
    // not run on the header's word, and none is produced.
    let mut without = from_snapshot("snapshot-without", &made, at, None);
    assert!(without.receive(&made.blocks[at + 1]).is_err());
    let (_, error) = without.db.last_rejected.clone().expect("refused");
    assert!(
        error.contains("this node has no reference of the state delta of block"),
        "{error}"
    );
    let producer_name: AccountNumber = "prod".parse().unwrap();
    let error = without
        .db
        .start_block(time(9), producer_name, 1, 5)
        .map(|_| ())
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("this node has no reference of the state delta of block"),
        "{error}"
    );
}

/// A chain whose only producer starts from a snapshot goes on: the
/// producer names the delta of the snapshot's head from the snapshot.
#[test]
fn a_producer_started_from_a_snapshot_produces_the_next_block() {
    let made = produced("snapshot-chain");
    let last = made.blocks.len() - 1;
    let head = id_of(&made.blocks[last]);
    let reference = made.node.deltas().reference(&head).unwrap();
    let mut producer = from_snapshot("snapshot-producer", &made, last, Some(reference));
    assert_eq!(producer.head(), head);
    let next = producer.produce(vec![script(200, &[Op::Put(b"erin", vec![3; 40])])]);
    assert_eq!(next.block.header.previous, head);
    assert_eq!(
        next.block.header.blockNum,
        made.blocks[last].block.header.blockNum + 1
    );
    assert_eq!(next.block.header.previousDelta, Some(reference));
    // A node that ran every block takes it: the delta it made of the
    // snapshot's head is the one the block names
    let Produced {
        node: mut validator,
        ..
    } = made;
    validator.receive(&next).unwrap();
    assert_eq!(validator.state(), producer.state());
    // and the chain goes on from there, through a restart of its producer
    let after = producer.produce(Vec::new());
    validator.receive(&after).unwrap();
    let mut producer = reopened(producer);
    let third = producer.produce(Vec::new());
    assert_eq!(third.block.header.previous, id_of(&after));
    validator.receive(&third).unwrap();
}

#[test]
fn a_node_joins_by_applying_the_deltas_and_then_runs_blocks() {
    let Produced {
        node: mut producer,
        blocks,
        states,
    } = produced("served");
    let deltas = producer.deltas();
    let last = blocks.len() - 1;

    // The joining node: an empty store. It is given, for each block but
    // the last, the block's delta and the header of the block after it.
    let scratch = Scratch::new("joining");
    {
        let shared = SharedDatabase::open(
            &scratch.join("node"),
            &DatabaseConfig::with_sizes(1 << 28),
            OpenMode::CreateNew,
        )
        .unwrap();
        // (no state deltas service and no fork database: nothing here can run a block)
        let system_context = Rc::new(SystemContext::new(
            shared.clone(),
            WasmCache::new(16, None).unwrap(),
        ));
        let writer = shared.create_writer();
        let store = state_deltas::directory_of(&shared.directory());
        let mut head = None;
        for i in 0..last {
            let bytes = deltas
                .bytes(&id_of(&blocks[i]))
                .unwrap()
                .expect("the delta");
            let next = &blocks[i + 1].block.header;
            // bytes that are not the ones the header names are refused, and nothing is kept
            let mut wrong = bytes.clone();
            let at = wrong.len() / 2;
            wrong[at] ^= 1;
            let refused = state_deltas::apply_block_delta(
                &system_context,
                &writer,
                &wrong,
                next,
                Some(&store),
            );
            assert!(refused.is_err());
            // a delta that is not the next one is refused
            if i + 2 <= last {
                let later = &blocks[i + 2].block.header;
                let later_bytes = deltas.bytes(&id_of(&blocks[i + 1])).unwrap().unwrap();
                assert!(state_deltas::apply_block_delta(
                    &system_context,
                    &writer,
                    &later_bytes,
                    later,
                    Some(&store)
                )
                .is_err());
            }
            let joined = state_deltas::apply_block_delta(
                &system_context,
                &writer,
                &bytes,
                next,
                Some(&store),
            )
            .unwrap();
            assert_eq!(joined.head.blockId, id_of(&blocks[i]));
            // the state is the producer's at that block, row for row
            assert_eq!(
                state_of(&shared, &shared.get_head()),
                states[i],
                "after the delta of block {}",
                i + 2
            );
            // applied once: the same delta again is refused
            assert!(state_deltas::apply_block_delta(
                &system_context,
                &writer,
                &bytes,
                next,
                Some(&store)
            )
            .is_err());
            head = Some(joined.head);
        }
        state_deltas::finish_join(&system_context, &writer, &head.unwrap()).unwrap();
    }

    // It is opened again as a node, and from here it runs blocks: the
    // last one the producer made, and those it makes from now on.
    let (shared, system_context) = context(&scratch, OpenMode::ReadWrite);
    let mut db = ForkDb::new(system_context.clone()).unwrap();
    db.set_term(1);
    let mut joined = Node {
        scratch,
        shared,
        system_context,
        db,
    };
    assert_eq!(joined.head(), id_of(&blocks[last - 1]));
    assert_eq!(joined.state(), states[last - 1]);
    joined.receive(&blocks[last]).unwrap();
    assert_eq!(joined.state(), states[last]);
    for n in 0..3 {
        let block = producer.produce(vec![script(
            100 + n,
            &[Op::Put(b"alice", vec![n as u8; 40]), Op::Remove(b"dave")],
        )]);
        joined
            .receive(&block)
            .unwrap_or_else(|e| panic!("block {}: {e}", block.block.header.blockNum));
        assert_eq!(joined.state(), producer.state());
        assert_eq!(joined.head(), producer.head());
    }
    let _ = &joined.scratch;
}

/// A CHAIN WITH NO TABLE 31 (doc/consensus/claims-build.md, H.4; H.8,
/// test 12). The first block stores the code of its service and leaves
/// no row under the number 31 of `native`, and no later block leaves one:
/// the state after each block has none, and the delta of each block has
/// no record there. A node that joins by those deltas, and a node whose
/// state came from a snapshot, hold the producer's state row for row and
/// run the block after. A delta that does have a row there is refused
/// where it is applied, as a row of any table a node does not know.
#[test]
fn a_chain_with_no_table_31_is_joined_by_its_deltas_and_from_a_snapshot() {
    let made = produced("no-table-31");
    let last = made.blocks.len() - 1;
    let under_31 = |key: &[u8]| key.starts_with(&[0, 31]);
    for (i, state) in made.states.iter().enumerate() {
        let rows: Vec<_> = state
            .keys()
            .filter(|(db, key)| *db == state_delta::NATIVE && under_31(key))
            .collect();
        assert!(rows.is_empty(), "the state after block {}: {rows:?}", i + 2);
    }
    let deltas = made.node.deltas();
    let delta_of = |i: usize| {
        deltas
            .bytes(&id_of(&made.blocks[i]))
            .unwrap()
            .expect("the delta")
    };
    // (the delta of the first block is the one that has its code's row)
    let stored_code = [0, psibase::CODE_BY_HASH_TABLE as u8];
    assert!(kinds(&delta_of(0), state_delta::NATIVE)
        .keys()
        .any(|key| key.starts_with(&stored_code)));
    for i in 0..last {
        let records: Vec<_> = kinds(&delta_of(i), state_delta::NATIVE)
            .into_keys()
            .filter(|key| under_31(key))
            .collect();
        assert!(
            records.is_empty(),
            "the delta of block {}: {records:?}",
            i + 2
        );
    }

    // JOINED BY THE DELTAS: the state after each is the producer's.
    let scratch = Scratch::new("no-table-31-joining");
    {
        let shared = SharedDatabase::open(
            &scratch.join("node"),
            &DatabaseConfig::with_sizes(1 << 28),
            OpenMode::CreateNew,
        )
        .unwrap();
        let system_context = Rc::new(SystemContext::new(
            shared.clone(),
            WasmCache::new(16, None).unwrap(),
        ));
        let writer = shared.create_writer();
        let store = state_deltas::directory_of(&shared.directory());
        let mut head = None;
        for i in 0..last {
            let joined = state_deltas::apply_block_delta(
                &system_context,
                &writer,
                &delta_of(i),
                &made.blocks[i + 1].block.header,
                Some(&store),
            )
            .unwrap();
            assert_eq!(state_of(&shared, &shared.get_head()), made.states[i]);
            head = Some(joined.head);
        }
        state_deltas::finish_join(&system_context, &writer, &head.unwrap()).unwrap();
    }
    let (shared, system_context) = context(&scratch, OpenMode::ReadWrite);
    let mut db = ForkDb::new(system_context.clone()).unwrap();
    db.set_term(1);
    let mut joined = Node {
        scratch,
        shared,
        system_context,
        db,
    };
    joined.receive(&made.blocks[last]).unwrap();
    assert_eq!(joined.state(), made.states[last]);

    // FROM A SNAPSHOT of the state after the chain's fourth block.
    let at = 3;
    let named = made.blocks[at + 1].block.header.previousDelta;
    let mut loaded = from_snapshot("no-table-31-loaded", &made, at, named);
    assert_eq!(loaded.state(), made.states[at]);
    for (block, state) in made.blocks[at + 1..].iter().zip(&made.states[at + 1..]) {
        loaded.receive(block).unwrap();
        assert_eq!(loaded.state(), *state);
    }

    // A DELTA WITH A ROW THERE IS REFUSED WHERE IT IS APPLIED: the row a
    // node once kept there for a code (under the number, the index and
    // the first 8 bytes of the code's hash: those 8 bytes and the hash),
    // bytes of no form, and a removal.
    let hash = psibase::sha256(b"some code");
    let mut old_key = vec![0u8, 31, 0];
    old_key.extend_from_slice(&hash[..8]);
    let mut old_row = hash[..8].to_vec();
    old_row.extend_from_slice(&hash[..]);
    let apply = |key: &[u8], value: Option<&[u8]>| -> Result<(), String> {
        let mut delta = state_delta::Writer::new(8, 8);
        match value {
            Some(value) => delta.put(state_delta::NATIVE, key, value),
            None => delta.remove(state_delta::NATIVE, key),
        }
        let bytes = delta.finish();
        let writer = joined.shared.create_writer();
        let database = Database::new(joined.shared.clone(), joined.shared.get_head());
        let _session = database.start_write(writer.clone()).unwrap();
        state_deltas::apply(&database, &bytes)
            .map(|_| ())
            .map_err(|e| e.to_string())
    };
    for (key, value) in [
        (&old_key[..], Some(&old_row[..])),
        (&old_key[..], Some(&b"any bytes"[..])),
        (&old_key[..], None),
        (&[0, 31, 0][..], Some(&old_row[..])),
    ] {
        assert_eq!(
            apply(key, value),
            Err("state delta: native table 31: Unrecognized key in nativeConstrained".to_string()),
            "key {key:?}, {} bytes",
            value.map_or(0, |v| v.len())
        );
    }
}

/// What the write log adds to the thread that executes: the same writes
/// to one write session with and without it. A measurement, not a check:
/// `cargo test --release -p psinode-native --test state_deltas -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn what_the_write_log_costs_the_executing_thread() {
    let scratch = Scratch::new("cost");
    let shared = SharedDatabase::open(
        &scratch.join("node"),
        &DatabaseConfig::with_sizes(1 << 28),
        OpenMode::CreateNew,
    )
    .unwrap();
    let writer = shared.create_writer();
    const TRANSACTIONS: u32 = 2_000;
    const WRITES: u32 = 100;
    let run = |logged: bool| {
        let database = Database::new(shared.clone(), shared.get_head());
        let _block = database.start_write(writer.clone()).unwrap();
        // (the delta thread's part: taking the records)
        let reader = logged.then(|| {
            let (sender, receiver) = std::sync::mpsc::channel::<Vec<u8>>();
            database.set_write_log(sender).unwrap();
            std::thread::spawn(move || {
                receiver
                    .iter()
                    .map(|segment| segment.len() as u64)
                    .sum::<u64>()
            })
        });
        let mut key = [0u8; 24];
        let value = [0x5au8; 100];
        let started = std::time::Instant::now();
        for t in 0..TRANSACTIONS {
            let transaction = database.start_write(writer.clone()).unwrap();
            for w in 0..WRITES {
                key[..4].copy_from_slice(&(t % 500).to_be_bytes());
                key[4..8].copy_from_slice(&w.to_be_bytes());
                database
                    .kv_put_raw(psibase::DbId::Service, &key, &value)
                    .unwrap();
            }
            transaction.commit().unwrap();
        }
        let time = started.elapsed();
        drop(_block);
        drop(database);
        (time, reader.map(|reader| reader.join().unwrap()))
    };
    run(false);
    run(true);
    let mut sums = [std::time::Duration::ZERO; 2];
    for _ in 0..5 {
        sums[0] += run(false).0;
        let (time, bytes) = run(true);
        sums[1] += time;
        assert_eq!(
            bytes,
            Some((TRANSACTIONS * WRITES) as u64 * (10 + 24 + 100))
        );
    }
    let writes = (5 * TRANSACTIONS * WRITES) as f64;
    let per = |d: std::time::Duration| d.as_nanos() as f64 / writes;
    eprintln!(
        "{} transactions of {} writes (24-byte key, 100-byte value), 5 rounds: {:.1} ns a write without the log, {:.1} ns with it: {:+.1} ns a write, {:+.0} ns a transaction",
        TRANSACTIONS,
        WRITES,
        per(sums[0]),
        per(sums[1]),
        per(sums[1]) - per(sums[0]),
        (per(sums[1]) - per(sums[0])) * WRITES as f64
    );
}

/// L4 of doc/consensus/header-v2.md: a claim that names no service has
/// exactly the empty proof. The producer of this chain has no key; its
/// blocks carry the empty signature. The same block with one byte of
/// signature is refused by a node that runs it
/// (doc/consensus/vectors/claim-without-service.json).
#[test]
fn a_block_of_a_producer_without_a_key_has_the_empty_signature() {
    let vectors: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/claim-without-service.json"
    ))
    .unwrap();
    assert_eq!(
        vectors["claim"].as_str().unwrap(),
        psio::hex::to_hex(&psio::to_pssz(&psibase::Claim::default())).to_lowercase()
    );
    let why = vectors["why"].as_str().unwrap();
    let made = produced("no-key");
    let mut validator = Node::new("no-key-validator");
    let last = 3;
    for block in &made.blocks[..last] {
        assert!(block.signature.is_empty());
        validator
            .receive(block)
            .unwrap_or_else(|e| panic!("block {}: {e}", block.block.header.blockNum));
    }
    let mut cases = 0;
    for case in vectors["cases"].as_array().unwrap() {
        if case["where"] != "a block's signature" {
            continue;
        }
        cases += 1;
        let proof = psio::hex::from_hex(case["proof"].as_str().unwrap()).unwrap();
        let mut block = made.blocks[last].clone();
        block.signature = proof;
        let prev = validator.db.get_head_state().clone();
        let result = execute_block(
            &validator.system_context,
            validator.db.writer(),
            &prev,
            &block,
        );
        match case["outcome"].as_str().unwrap() {
            "refused" => {
                let text = result
                    .err()
                    .expect("the block is refused")
                    .error
                    .to_string();
                assert!(text.contains(why), "{text}");
                assert!(validator.receive(&block).is_err());
            }
            "accepted" => assert!(
                result.is_ok(),
                "{:?}",
                result.err().map(|f| f.error.to_string())
            ),
            other => panic!("{other}"),
        }
    }
    assert_eq!(cases, 3);
    // the block as it was made becomes the head
    validator.receive(&made.blocks[last]).unwrap();
}

/// state-deltas.md, section 12: a node started with other parameters
/// than its files were made with refuses to start. The merge thread is
/// not started at all, and the error is the start's own (it was only a
/// line the thread logged before it ended, with the node running on).
#[test]
fn a_merge_thread_is_not_started_with_other_parameters_than_its_files_were_made_with() {
    use psinode_native::state_delta_merger::{
        merged_directory, sets_directory, state_file, MergeThread,
    };
    use psinode_native::state_delta_set::{Merger, Params};
    let scratch = Scratch::new("merge-thread-parameters");
    let shared = SharedDatabase::open(
        &scratch.join("node"),
        &DatabaseConfig::with_sizes(1 << 28),
        OpenMode::CreateNew,
    )
    .unwrap();
    let deltas = state_deltas::directory_of(&shared.directory());
    std::fs::create_dir_all(&deltas).unwrap();
    let made_with = Params {
        fan_out: 2,
        lowest_level: 2,
        rate: 100_000_000,
    };
    let merger = Merger::open(
        made_with,
        &merged_directory(&deltas),
        Some(&sets_directory(&deltas)),
        Some(&state_file(&deltas)),
    )
    .unwrap();
    std::fs::write(state_file(&deltas), merger.state_text()).unwrap();
    drop(merger);

    // the same parameters: it starts, and stops when dropped
    let thread = MergeThread::start(shared.share(), deltas.clone(), made_with, 0)
        .expect("the parameters of the files");
    assert_eq!(thread.failure(), None);
    drop(thread);

    let other = Params {
        fan_out: 4,
        lowest_level: 2,
        rate: 100_000_000,
    };
    let error = match MergeThread::start(shared.share(), deltas.clone(), other, 0) {
        Ok(_) => panic!("started with other parameters"),
        Err(error) => error,
    };
    assert!(
        error.contains("this node's merged deltas were made with fan-out 2, lowest level 2 and rate 100000000, and it is started with 4, 2 and 100000000"),
        "{error}"
    );
}

/// A row of `native` in a delta a joiner applies is held to what a write
/// in a block gets: no block could have left any other row there. The
/// refusal names the table and gives the write check's own text.
#[test]
fn a_native_row_no_block_could_have_written_is_refused_when_applied() {
    use psibase as nt;
    let mut node = Node::new("native-rows");
    node.produce(Vec::new());
    let before = node.state();
    let key_of = |table: u16| vec![(table >> 8) as u8, table as u8, 0];
    let apply = |records: &dyn Fn(&mut state_delta::Writer)| -> Result<[u64; 3], String> {
        let mut delta = state_delta::Writer::new(3, 3);
        records(&mut delta);
        let bytes = delta.finish();
        let writer = node.shared.create_writer();
        let database = Database::new(node.shared.clone(), node.shared.get_head());
        let _session = database.start_write(writer.clone()).unwrap();
        state_deltas::apply(&database, &bytes)
            .map(|applied| applied.records)
            .map_err(|e| e.to_string())
    };
    let put = |key: Vec<u8>, value: Vec<u8>| {
        apply(&move |delta| delta.put(state_delta::NATIVE, &key, &value))
    };
    let refused = |key: Vec<u8>, value: Vec<u8>| {
        put(key.clone(), value)
            .err()
            .unwrap_or_else(|| panic!("not refused: key {key:?}"))
    };

    // The form of each table's row.
    for (table, what) in [
        (nt::STATUS_TABLE, "StatusRow"),
        (nt::CODE_TABLE, "CodeRow"),
        (nt::CODE_BY_HASH_TABLE, "CodeByHashRow"),
        (nt::TRANSACTION_WASM_CONFIG_TABLE, "WasmConfigRow"),
        (nt::PROOF_WASM_CONFIG_TABLE, "WasmConfigRow"),
        (nt::CONFIG_TABLE, "ConfigRow"),
        (nt::SCHEDULED_SNAPSHOT_TABLE, "ScheduledSnapshotRow"),
        (nt::INDEX_CONFIG_TABLE, "IndexConfigRow"),
        (nt::DELTA_COMMIT_TABLE, "DeltaCommitRow"),
        (nt::RECENT_BLOCK_TABLE, "RecentBlockRow"),
        (nt::CODE_ID_TABLE, "CodeIdRow"),
        (nt::CLAIM_GAS_TABLE, "ClaimGasRow"),
        (nt::DELTA_ATTEST_TABLE, "DeltaAttestRow"),
    ] {
        assert_eq!(
            refused(key_of(table), b"junk".to_vec()),
            format!("state delta: native table {table}: {what} has invalid format")
        );
    }
    // A row of the right form under another key.
    let mut config = nt::ConfigRow::default();
    let wrong = vec![0, nt::CONFIG_TABLE as u8, 1];
    assert_eq!(
        refused(wrong, psio::to_pssz(&config)),
        "state delta: native table 7: ConfigRow has incorrect key"
    );
    let commit = nt::DeltaCommitRow {
        producer: AccountNumber::from(11u64),
        through: 7,
        commit: [1u8; 32].into(),
    };
    let other = psio::to_key(&nt::delta_commit_key(8, commit.producer));
    assert_eq!(
        refused(other, psio::to_pssz(&commit)),
        "state delta: native table 25: DeltaCommitRow has incorrect key"
    );
    assert_eq!(
        refused(
            vec![0, nt::DELTA_ATTEST_TABLE as u8, 1],
            psio::to_pssz(&nt::DeltaAttestRow::default())
        ),
        "state delta: native table 26: DeltaAttestRow has incorrect key"
    );
    // The record of recent blocks (table 30,
    // doc/consensus/claims-build.md 2.2), which the node alone writes at
    // the end of a block: the row under its slot's key, and the block its
    // id names (the id's first 4 bytes, most significant first) one that
    // writes that slot. FAULT: a delta that plants the id of a block of
    // another fork, or of no block, under a slot transactions then name.
    let recent = |slot: u8, block: u32| {
        let mut id = [7u8; 32];
        id[..4].copy_from_slice(&block.to_be_bytes());
        nt::RecentBlockRow { slot, blockId: id }
    };
    let row = recent(3, 387);
    assert_eq!(
        psio::to_key(&row.key()),
        [0, 30, 0, 3],
        "the key: table, index, slot"
    );
    assert_eq!(psio::to_pssz(&row).len(), 33);
    assert_eq!(
        refused(psio::to_key(&row.key()), psio::to_pssz(&row)[..32].to_vec()),
        "state delta: native table 30: RecentBlockRow has invalid format"
    );
    assert_eq!(
        refused(psio::to_key(&nt::recent_block_key(4)), psio::to_pssz(&row)),
        "state delta: native table 30: RecentBlockRow has incorrect key"
    );
    for (slot, block) in [
        // another slot than the block's number has
        (4u8, 387u32),
        // the old slot, for a block that is no multiple of 8,192
        (128, 387),
        // the recent slot of the multiple, for the old slot's row
        (129, 8192 + 1),
        // no block has the numbers 0 and 1
        (0, 0),
        (128, 0),
        (1, 1),
        // the first block stands in the first old slot, the third does not
        (128, 3),
    ] {
        let row = recent(slot, block);
        assert_eq!(
            refused(psio::to_key(&row.key()), psio::to_pssz(&row)),
            "state delta: native table 30: RecentBlockRow's block does not write its slot",
            "slot {slot}, block {block}"
        );
    }
    for (slot, block) in [
        (3u8, 387u32),
        (2, 2),
        (128, 2),
        (0, 8192),
        (129, 8192),
        (127, 255),
    ] {
        let row = recent(slot, block);
        assert!(
            put(psio::to_key(&row.key()), psio::to_pssz(&row)).is_ok(),
            "slot {slot}, block {block}"
        );
    }
    // Both kinds of node-owned row can occur in one delta.
    let root = key_of(nt::DEPLOYMENT_TABLE);
    assert_eq!(root, [0, 33, 0]);
    let mut link = vec![0; 9];
    link.extend_from_slice(&[7; 32]);
    apply(&|delta| {
        delta.put(
            state_delta::NATIVE,
            &psio::to_key(&row.key()),
            &psio::to_pssz(&row),
        );
        delta.put(state_delta::NATIVE, &root, &link);
    })
    .unwrap();
    assert_eq!(
        refused(root.clone(), psio::to_pssz(&row)),
        "state delta: native table 33: invalid deployment link length"
    );
    apply(&|delta| delta.remove(state_delta::NATIVE, &root)).unwrap();

    // A row of the record is never removed.
    assert_eq!(
        apply(&|delta| delta.remove(state_delta::NATIVE, &[0, 30, 0, 3])).unwrap_err(),
        "state delta: native table 30: Unrecognized key in nativeConstrained"
    );
    // The binding of code ids (table 31, doc/consensus/claims-build.md
    // 3.1), which the node alone writes when a code row is put: the row
    // under its id's key, its id the first 8 bytes of its hash and not
    // zero. The rows are the vector file's, which the C++ node reads too.
    // FAULT: a delta that gives an id to code whose hash does not begin
    // with it, which a claim naming that id would then be checked by.
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/code-id.json"
    ))
    .unwrap();
    let unhex = |text: &serde_json::Value| -> Vec<u8> {
        let text = text.as_str().unwrap();
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    };
    assert_eq!(file["table"]["number"].as_u64(), Some(31));
    let mut texts = std::collections::BTreeSet::new();
    let mut taken = 0;
    for case in file["table"]["rows"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let result = put(unhex(&case["key"]), unhex(&case["value"]));
        match case["outcome"].as_str().unwrap() {
            "accepted" => {
                assert!(result.is_ok(), "{name}: {result:?}");
                taken += 1;
            }
            "refused" => {
                let why = case["why"].as_str().unwrap();
                assert_eq!(
                    result.err(),
                    Some(format!("state delta: native table 31: {why}")),
                    "{name}"
                );
                texts.insert(why.to_string());
            }
            other => panic!("{name}: outcome {other}"),
        }
    }
    assert_eq!((taken, texts.len()), (2, 3), "form, key, id: {texts:?}");
    // A binding is never removed.
    let bound = unhex(&file["table"]["row"]["key"]);
    assert_eq!(
        apply(&|delta| delta.remove(state_delta::NATIVE, &bound)).unwrap_err(),
        "state delta: native table 31: Unrecognized key in nativeConstrained"
    );
    // THE CHECK IS OF THE ROW ALONE, as every check of a delta's row
    // (state-deltas.md, 3a: without the row before): another well-formed
    // row over an id the first block bound is taken. That an id is bound
    // once is held by the nodes that ran the blocks and signed the state.
    let first_bound = {
        let database = Database::new(node.shared.clone(), node.shared.get_head());
        let _reading = database.start_read().unwrap();
        database
            .kv_greater_equal_raw(nt::DbId::Native, &[0, 31, 0], 3)
            .unwrap()
            .expect("the first block bound its code")
    };
    let mut other_hash = first_bound.value.clone();
    other_hash[39] ^= 1;
    assert_ne!(other_hash, first_bound.value);
    let taken = put(first_bound.key.clone(), other_hash);
    assert!(taken.is_ok(), "{taken:?}");
    // A limit of the write check.
    config.maxKeySize = 129;
    assert_eq!(
        refused(psio::to_key(&config.key()), psio::to_pssz(&config)),
        "state delta: native table 7: maxKeySize too big for the storage engine"
    );
    // A code whose hash is another.
    let code = nt::CodeByHashRow {
        codeHash: [9u8; 32].into(),
        vmType: 0,
        vmVersion: 0,
        inflatedSize: 0,
        code: b"not this".to_vec(),
    };
    assert_eq!(
        refused(psio::to_key(&code.key()), psio::to_pssz(&code)),
        "state delta: native table 3: CodeByHashRow has incorrect codeHash"
    );
    // A byte after a code row is one more byte of its code (the code is
    // the row's last member): the row is of the right form and its hash
    // is another.
    let hashed_code = nt::CodeByHashRow {
        codeHash: psibase::sha256(b"not this"),
        ..code.clone()
    };
    let mut longer = psio::to_pssz(&hashed_code);
    longer.push(0);
    assert_eq!(
        refused(psio::to_key(&hashed_code.key()), longer),
        "state delta: native table 3: CodeByHashRow has incorrect codeHash"
    );
    // A CODE ROW IS HELD TO THE STORED-CODE RULE as a write in a block is
    // (doc/consensus/claims.md, section 5), after its form, hash and key:
    // the stated size within the limit, the code one Brotli stream, and
    // that stream inflating to exactly the size. No block could have left
    // another row, and a node that took one would count and load it by a
    // size that is not its code's.
    let code_row = |inflated_size: u32, code: Vec<u8>| nt::CodeByHashRow {
        codeHash: psibase::sha256(&code),
        vmType: 0,
        vmVersion: 0,
        inflatedSize: inflated_size,
        code,
    };
    let stream = psibase::code_not_compressed(b"sixteen bytes!!!");
    for (row, why) in [
        // (bytes that are no stream: the row of the right form above)
        (hashed_code.clone(), psibase::NotCode::NotAStream),
        (code_row(15, stream.clone()), psibase::NotCode::OtherSize),
        (code_row(17, stream.clone()), psibase::NotCode::OtherSize),
        (
            code_row(16, [&stream[..], &[0][..]].concat()),
            psibase::NotCode::BytesAfterTheEnd,
        ),
        (
            code_row(psibase::MAX_INFLATED_CODE + 1, stream.clone()),
            psibase::NotCode::AboveTheLimit,
        ),
    ] {
        assert_eq!(
            refused(psio::to_key(&row.key()), psio::to_pssz(&row)),
            format!("state delta: native table 3: {}", why.text()),
            "stated {}, {} bytes of code",
            row.inflatedSize,
            row.code.len()
        );
    }
    // The hash and the key come first: a row that is wrong both ways is
    // told of its hash.
    let both = nt::CodeByHashRow {
        codeHash: [9u8; 32].into(),
        ..code_row(15, stream.clone())
    };
    assert_eq!(
        refused(psio::to_key(&both.key()), psio::to_pssz(&both)),
        "state delta: native table 3: CodeByHashRow has incorrect codeHash"
    );
    // Any 44 bytes are a row of a commit (it has no member of variable size).
    assert_eq!(psio::to_pssz(&commit).len(), 44);
    assert_eq!(
        refused(
            psio::to_key(&nt::delta_commit_key(commit.through, commit.producer)),
            vec![1u8; 44]
        ),
        "state delta: native table 25: DeltaCommitRow has incorrect key"
    );
    for wrong in [vec![1u8; 43], vec![1u8; 45]] {
        assert_eq!(
            refused(
                psio::to_key(&nt::delta_commit_key(commit.through, commit.producer)),
                wrong
            ),
            "state delta: native table 25: DeltaCommitRow has invalid format"
        );
    }
    // The wasm configuration: the row's form, its key, the memories of an
    // execution, the ceilings, the floor of the stack, then the two
    // policies, in that order.
    let mut wasm = nt::WasmConfigRow::default();
    let wasm_key = psio::to_key(&nt::WasmConfigRow::key(nt::TRANSACTION_WASM_CONFIG_TABLE));
    assert!(
        put(wasm_key.clone(), psio::to_pssz(&wasm)).is_ok(),
        "the default configuration"
    );
    wasm.vmOptions.max_pages = u32::MAX;
    let refusal = refused(wasm_key.clone(), psio::to_pssz(&wasm));
    assert!(
        refusal.starts_with("state delta: native table 5: wasm configuration: ")
            && refusal.contains(", above its ceiling of "),
        "{refusal}"
    );
    // No table larger than a slot of the engine's instance pool holds,
    // 65,536 elements (gofractally/psibase#3399).
    let mut wasm = nt::WasmConfigRow::default();
    wasm.vmOptions.max_table_elements = 65_536;
    assert!(
        put(wasm_key.clone(), psio::to_pssz(&wasm)).is_ok(),
        "a table of as many elements as a slot holds"
    );
    wasm.vmOptions.max_table_elements = 65_537;
    assert_eq!(
        refused(wasm_key.clone(), psio::to_pssz(&wasm)),
        "state delta: native table 5: wasm configuration: max_table_elements is 65537, \
         above its ceiling of 65536"
    );
    // The stack is no less than an entry under the limits costs at the
    // least (claims-build.md, 4.3, B2d): 24 bytes in the limits for
    // services, 48 in the limits for proofs. Under less, no entry is
    // entered there, whatever the code.
    for (table, floor) in [
        (nt::TRANSACTION_WASM_CONFIG_TABLE, 24),
        (nt::PROOF_WASM_CONFIG_TABLE, 48),
    ] {
        let key = psio::to_key(&nt::WasmConfigRow::key(table));
        let mut wasm = nt::WasmConfigRow::default();
        for stack in [0, floor - 1] {
            wasm.vmOptions.max_stack_bytes = stack;
            assert_eq!(
                refused(key.clone(), psio::to_pssz(&wasm)),
                format!(
                    "state delta: native table {table}: wasm configuration: \
                     max_stack_bytes is {stack}, under its floor of {floor}"
                )
            );
        }
        wasm.vmOptions.max_stack_bytes = floor;
        assert!(
            put(key.clone(), psio::to_pssz(&wasm)).is_ok(),
            "table {table}: the least its entry costs"
        );
    }
    // The limits for proofs are held to 512 pages (claims-build.md, 4.1,
    // "Memory"); the limits for transactions with as many are taken.
    let mut wasm = nt::WasmConfigRow::default();
    let proofs_key = psio::to_key(&nt::WasmConfigRow::key(nt::PROOF_WASM_CONFIG_TABLE));
    assert!(
        put(proofs_key.clone(), psio::to_pssz(&wasm)).is_ok(),
        "512 pages for proofs"
    );
    wasm.vmOptions.max_pages = 513;
    assert_eq!(
        refused(proofs_key, psio::to_pssz(&wasm)),
        "state delta: native table 6: wasm configuration for proofs: max_pages is 513, \
         above its ceiling of 512"
    );
    assert!(
        put(wasm_key.clone(), psio::to_pssz(&wasm)).is_ok(),
        "513 pages for transactions"
    );
    // And to a table of 8,192 elements (4.1, "Tables"); the limits for
    // transactions with more are taken.
    let mut wasm = nt::WasmConfigRow::default();
    let proofs_key = psio::to_key(&nt::WasmConfigRow::key(nt::PROOF_WASM_CONFIG_TABLE));
    wasm.vmOptions.max_table_elements = 8_193;
    assert_eq!(
        refused(proofs_key, psio::to_pssz(&wasm)),
        "state delta: native table 6: wasm configuration for proofs: max_table_elements is \
         8193, above its ceiling of 8192"
    );
    assert!(
        put(wasm_key.clone(), psio::to_pssz(&wasm)).is_ok(),
        "a table of 8,193 elements for transactions"
    );
    // A status row whose head's header has four more places, each
    // holding nothing: a reader that skips reads it as a status row whose
    // head has the id of its header packed again. The strict reader of
    // the row descends into the header and refuses the row, so it does
    // not come to the check of the head's id.
    let mut header = psibase::BlockHeader::default();
    header.blockNum = 3;
    header.newConsensus = Some(Default::default());
    header.authCode = Some(Default::default());
    let status = nt::StatusRow {
        debug: None,
        chainId: [3u8; 32].into(),
        current: header.clone(),
        head: Some(psibase::BlockInfo {
            header: header.clone(),
            blockId: psibase::block_id(&header),
        }),
        consensus: Default::default(),
    };
    let packed = psio::to_pssz(&status);
    let plain = psio::to_pssz(&header);
    let mut more = (152u32 + 8 + 16).to_le_bytes().to_vec();
    more.extend_from_slice(&plain[4..4 + 152]);
    for place in 0..2 {
        let at = 4 + 152 + 4 * place;
        more.extend_from_slice(
            &(u32::from_le_bytes(plain[at..at + 4].try_into().unwrap()) + 16).to_le_bytes(),
        );
    }
    for _ in 0..4 {
        more.extend_from_slice(&((plain.len() - 4 + 16) as u32).to_le_bytes());
    }
    more.extend_from_slice(&plain[4 + 152 + 8..]);
    let at = |n: usize| u32::from_le_bytes(packed[n..n + 4].try_into().unwrap()) as usize;
    let (head, consensus) = (4 + at(4 + 36), 4 + at(4 + 40));
    let mut other_row = packed[..4 + 40].to_vec();
    other_row.extend_from_slice(&((consensus - 4 + 16) as u32).to_le_bytes());
    other_row.extend_from_slice(&packed[4 + 44..head + 4 + 36]);
    other_row.extend_from_slice(&more);
    other_row.extend_from_slice(&packed[consensus..]);
    let read: nt::StatusRow = psio::from_pssz(&other_row).expect("a reader that skips reads it");
    assert_eq!(read, status);
    assert_eq!(
        refused(psio::to_key(&nt::status_key()), other_row),
        "state delta: native table 1: StatusRow has invalid format"
    );
    assert!(
        put(psio::to_key(&nt::status_key()), packed).is_ok(),
        "the row as it is packed"
    );

    // A table that is no table of `native`, written or removed; a key too short to name one.
    assert_eq!(
        refused(key_of(nt::SNAPSHOT_TABLE), b"row".to_vec()),
        "state delta: native table 11: Unrecognized key in nativeConstrained"
    );
    assert_eq!(
        apply(&|delta| delta.remove(state_delta::NATIVE, &[0, nt::SNAPSHOT_TABLE as u8, 0]))
            .unwrap_err(),
        "state delta: native table 11: Unrecognized key in nativeConstrained"
    );
    assert_eq!(
        refused(vec![7], b"row".to_vec()),
        "state delta: native table none: Unrecognized key in nativeConstrained"
    );
    assert_eq!(node.state(), before, "nothing of a refused delta is kept");

    // What a block could have written is applied: rows of the right
    // form under their keys, the notify table unchecked, a removal.
    config.maxKeySize = 64;
    let commit_key = psio::to_key(&nt::delta_commit_key(commit.through, commit.producer));
    // (A code row: a stream that inflates to the size stated. What it
    // inflates to is not looked at: code is not admitted here.)
    let hashed = code_row(16, stream.clone());
    let mut records: Vec<(Vec<u8>, Option<Vec<u8>>)> = vec![
        (psio::to_key(&config.key()), Some(psio::to_pssz(&config))),
        (commit_key, Some(psio::to_pssz(&commit))),
        (
            psio::to_key(&nt::delta_attest_key()),
            Some(psio::to_pssz(&nt::DeltaAttestRow::default())),
        ),
        (psio::to_key(&hashed.key()), Some(psio::to_pssz(&hashed))),
        (key_of(nt::NOTIFY_TABLE), Some(b"anything".to_vec())),
        (
            psio::to_key(&nt::delta_commit_key(3, commit.producer)),
            None,
        ),
    ];
    records.sort();
    let applied = apply(&|delta| {
        for (key, value) in &records {
            match value {
                Some(value) => delta.put(state_delta::NATIVE, key, value),
                None => delta.remove(state_delta::NATIVE, key),
            }
        }
    });
    assert_eq!(applied, Ok([5, 1, 0]));
}

/// AN ACCOUNT WHOSE PRIMARY IS 0 IS NO ACCOUNT, AND NO DELTA BRINGS A ROW
/// OF ONE (gofractally/psibase#3374). The primary of a number is the
/// number with its lowest 8 bits made zero: these are the numbers 0 to
/// 255. A code row of 0, of 1 or of 255 in a delta a joiner applies is
/// refused as a put of it in a block is, in the same words; the same row
/// for 256, the first number that is an account, is taken. No block could
/// have left such a row.
#[test]
fn a_code_row_of_no_account_in_a_delta_is_refused() {
    let mut node = Node::new("no-account-code-row");
    node.produce(Vec::new());
    let put = |account: u64| -> Result<[u64; 3], String> {
        let row = psibase::CodeRow {
            codeNum: AccountNumber::new(account),
            flags: 0,
            codeHash: [0x11; 32],
            vmType: 0,
            vmVersion: 1,
        };
        let mut delta = state_delta::Writer::new(3, 3);
        delta.put(
            state_delta::NATIVE,
            &psio::to_key(&psibase::code_key(row.codeNum)),
            &psio::to_pssz(&row),
        );
        let bytes = delta.finish();
        let writer = node.shared.create_writer();
        let database = Database::new(node.shared.clone(), node.shared.get_head());
        let _session = database.start_write(writer.clone()).unwrap();
        state_deltas::apply(&database, &bytes)
            .map(|applied| applied.records)
            .map_err(|e| e.to_string())
    };
    for number in [0, 1, 255] {
        assert_eq!(
            put(number).err().as_deref(),
            Some(
                "state delta: native table 2: \
                 CodeRow is of no account: the primary of its account is 0"
            ),
            "number {number}"
        );
    }
    assert_eq!(put(256), Ok([1, 0, 0]));
}

/// The claim gas record (native table 32, doc/consensus/claims-build.md,
/// 4.2) in a delta a joiner applies: its row is held to its form and its
/// key, by the cases of the vector file (`table.rows` of `claim-gas.json`,
/// which the node program written in C++ is to read too), and is never
/// removed. That the record changed by its rule is not seen in one row:
/// the nodes that ran the blocks held to it. What a delta brought is the
/// record the node reads.
#[test]
fn a_claim_gas_row_in_a_delta_is_held_to_its_form_and_its_key() {
    let mut node = Node::new("claim-gas-rows");
    node.produce(Vec::new());
    let apply = |records: &dyn Fn(&mut state_delta::Writer)| -> Result<[u64; 3], String> {
        let mut delta = state_delta::Writer::new(3, 3);
        records(&mut delta);
        let bytes = delta.finish();
        let writer = node.shared.create_writer();
        let database = Database::new(node.shared.clone(), node.shared.get_head());
        let _session = database.start_write(writer.clone()).unwrap();
        state_deltas::apply(&database, &bytes)
            .map(|applied| applied.records)
            .map_err(|e| e.to_string())
    };
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/claim-gas.json"
    ))
    .unwrap();
    let unhex = |text: &serde_json::Value| -> Vec<u8> {
        let text = text.as_str().unwrap();
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    };
    let table = &file["table"];
    assert_eq!(table["number"].as_u64(), Some(32));
    let mut texts = std::collections::BTreeSet::new();
    let mut taken = 0;
    for case in table["rows"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let (key, value) = (unhex(&case["key"]), unhex(&case["value"]));
        let result = apply(&move |delta| delta.put(state_delta::NATIVE, &key, &value));
        match case["outcome"].as_str().unwrap() {
            "accepted" => {
                assert_eq!(result, Ok([1, 0, 0]), "{name}");
                taken += 1;
            }
            "refused" => {
                let why = case["why"].as_str().unwrap();
                assert_eq!(
                    result.err(),
                    Some(format!("state delta: native table 32: {why}")),
                    "{name}"
                );
                texts.insert(why.to_string());
            }
            other => panic!("{name}: outcome {other}"),
        }
    }
    assert_eq!((taken, texts.len()), (3, 2), "form, key: {texts:?}");
    // The row is never removed.
    let key = unhex(&table["key"]);
    assert_eq!(key, psio::to_key(&psibase::claim_gas_key()));
    assert_eq!(
        apply(&|delta| delta.remove(state_delta::NATIVE, &key)).unwrap_err(),
        "state delta: native table 32: Unrecognized key in nativeConstrained"
    );
    // What a delta brought is the record the node reads from that state.
    let row = unhex(&table["row"]["value"]);
    let mut delta = state_delta::Writer::new(3, 3);
    delta.put(state_delta::NATIVE, &key, &row);
    let bytes = delta.finish();
    let writer = node.shared.create_writer();
    let database = Database::new(node.shared.clone(), node.shared.get_head());
    let _session = database.start_write(writer.clone()).unwrap();
    let read = |database: &Database| {
        psinode_native::native_functions::claim_gas_record(database).map_err(|e| e.to_string())
    };
    assert_eq!(read(&database), Ok(psibase::claim_gas::DEFAULT_RECORD));
    state_deltas::apply(&database, &bytes).unwrap();
    let brought: psibase::ClaimGasRow = psio::from_pssz(&row).unwrap();
    assert_ne!(brought.record(), psibase::claim_gas::DEFAULT_RECORD);
    assert_eq!(read(&database), Ok(brought.record()));
}

/// An account's row of code entries (native table 34,
/// gofractally/psibase#3374) in a delta a joiner applies is held to the
/// canonical form a put in a block is held to, by the same one check: no
/// block could have left another row. That is so of a put record and of
/// what a part record makes of the row that is there. A removal is taken:
/// an account whose last entry was removed has no row.
///
/// The deltas are applied in ONE session, each on what the one before
/// left, and the row is read back after each: a put that is there, a
/// change of it, the refusals over it, its removal, the refusals where
/// there is none. Then the vector file's rows, each as a put record.
#[test]
fn a_code_entries_row_in_a_delta_is_held_to_its_canonical_form() {
    const PREFIX: &str = "state delta: native table 34: ";
    const FORMAT: &str = "CodeEntriesRow has invalid format";
    const KEY: &str = "CodeEntriesRow has incorrect key";
    const NO_ACCOUNT: &str =
        "CodeEntriesRow is of an account whose primary is 0, which is no account";
    const NO_ENTRY: &str = "CodeEntriesRow has no entry: an account with no entry has no row";
    const KIND_ZERO: &str =
        "CodeEntriesRow has an entry of kind 0: an account's own program is in its code row";
    const ZERO_HASH: &str = "CodeEntriesRow has an entry whose hash is all zeros";
    const NOT_RISING: &str = "CodeEntriesRow's kinds do not strictly rise";
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/code-entries.json"
    ))
    .unwrap();
    assert_eq!(file["put"]["deltaPrefix"].as_str(), Some(PREFIX));
    let unhex = |text: &str| psio::hex::from_hex(text).unwrap();

    let mut node = Node::new("code-entries-rows");
    node.produce(Vec::new());
    let writer = node.shared.create_writer();
    let database = Database::new(node.shared.clone(), node.shared.get_head());
    let _session = database.start_write(writer.clone()).unwrap();
    let apply = |records: &dyn Fn(&mut state_delta::Writer)| -> Result<[u64; 3], String> {
        let mut delta = state_delta::Writer::new(3, 3);
        records(&mut delta);
        state_deltas::apply(&database, &delta.finish())
            .map(|applied| applied.records)
            .map_err(|e| e.to_string())
    };
    let stored = |key: &[u8]| database.kv_get_raw(psibase::DbId::Native, key).unwrap();
    let put = |key: &[u8], value: &[u8]| apply(&|delta| delta.put(state_delta::NATIVE, key, value));
    // The part record that makes `after` of `before`: their exclusive-or.
    let part = |key: &[u8], before: &[u8], after: &[u8]| {
        assert_eq!(before.len(), after.len());
        let xor: Vec<u8> = before.iter().zip(after).map(|(a, b)| a ^ b).collect();
        apply(&|delta| delta.part(state_delta::NATIVE, key, &xor))
    };
    let refused = |why: &str| Some(format!("{PREFIX}{why}"));

    let alice: AccountNumber = "alice".parse().unwrap();
    let key = psio::to_key(&psibase::code_entries_key(alice));
    let row = |entries: &[(u8, u8)]| {
        psio::to_pssz(&psibase::CodeEntriesRow {
            account: alice,
            entries: entries
                .iter()
                .map(|(kind, byte)| psibase::CodeEntry {
                    kind: *kind,
                    hash: [*byte; 32],
                })
                .collect(),
        })
    };
    let mut other_key = key.clone();
    other_key[10] ^= 1;
    // The rows with a member this node does not know, of the vector file:
    // a reader that skips such members reads a row from each.
    let wider: Vec<(String, Vec<u8>)> = file["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|case| case.get("skipping").is_some())
        .map(|case| {
            let value = unhex(case["value"].as_str().unwrap());
            assert!(psio::from_pssz::<psibase::CodeEntriesRow>(&value).is_ok());
            (case["name"].as_str().unwrap().to_string(), value)
        })
        .collect();
    assert!(wider.len() >= 4);
    let mut bad: Vec<(String, Vec<u8>, Vec<u8>, &str)> = vec![
        ("other bytes".into(), key.clone(), b"junk".to_vec(), FORMAT),
        (
            "another account's key".into(),
            other_key.clone(),
            row(&[(1, 0xab)]),
            KEY,
        ),
        // (an account whose primary is 0 is no account: the row of
        // account 0 and of the number 255, each under its own key)
        (
            "account 0".into(),
            psio::to_key(&psibase::code_entries_key(AccountNumber::new(0))),
            psio::to_pssz(&psibase::CodeEntriesRow {
                account: AccountNumber::new(0),
                entries: vec![psibase::CodeEntry {
                    kind: 1,
                    hash: [0xab; 32],
                }],
            }),
            NO_ACCOUNT,
        ),
        (
            "the account numbered 255".into(),
            psio::to_key(&psibase::code_entries_key(AccountNumber::new(255))),
            psio::to_pssz(&psibase::CodeEntriesRow {
                account: AccountNumber::new(255),
                entries: vec![psibase::CodeEntry {
                    kind: 1,
                    hash: [0xab; 32],
                }],
            }),
            NO_ACCOUNT,
        ),
        ("no entry".into(), key.clone(), row(&[]), NO_ENTRY),
        ("kind 0".into(), key.clone(), row(&[(0, 0xab)]), KIND_ZERO),
        (
            "a hash of zeros".into(),
            key.clone(),
            row(&[(1, 0)]),
            ZERO_HASH,
        ),
        (
            "a kind twice".into(),
            key.clone(),
            row(&[(1, 0xab), (1, 0xab)]),
            NOT_RISING,
        ),
    ];
    for (name, value) in &wider {
        bad.push((name.clone(), key.clone(), value.clone(), FORMAT));
    }

    // A PUT RECORD: the row is there after it.
    assert_eq!(stored(&key), None);
    let first = row(&[(1, 0xab), (7, 0xcd)]);
    assert_eq!(put(&key, &first), Ok([1, 0, 0]));
    assert_eq!(stored(&key), Some(first.clone()));

    // A PART RECORD changes the row that is there: another hash under a
    // kind, and another kind (still rising).
    let second = row(&[(1, 0xab), (7, 0xef)]);
    assert_eq!(part(&key, &first, &second), Ok([0, 0, 1]));
    assert_eq!(stored(&key), Some(second.clone()));
    let third = row(&[(1, 0xab), (9, 0xef)]);
    assert_eq!(part(&key, &second, &third), Ok([0, 0, 1]));
    assert_eq!(stored(&key), Some(third.clone()));
    // What a part record would make of it is held to the same form: one
    // that leaves a row no block could have left is refused in the rule's
    // words, and the row stays as it was.
    for (name, after, why) in [
        ("kind 0", row(&[(0, 0xab), (9, 0xef)]), KIND_ZERO),
        ("a hash of zeros", row(&[(1, 0xab), (9, 0)]), ZERO_HASH),
        ("a kind twice", row(&[(1, 0xab), (1, 0xef)]), NOT_RISING),
        ("kinds falling", row(&[(9, 0xab), (1, 0xef)]), NOT_RISING),
    ] {
        assert_eq!(part(&key, &third, &after).err(), refused(why), "{name}");
        assert_eq!(stored(&key), Some(third.clone()), "{name}");
    }
    // (the account's bytes changed: the row is another account's, under
    // this key; the size of an entry's fixed part changed: no row at all)
    let mut others = third.clone();
    others[4] ^= 1;
    assert_eq!(part(&key, &third, &others).err(), refused(KEY));
    let mut wrong_size = third.clone();
    wrong_size[24] ^= 1;
    assert_eq!(part(&key, &third, &wrong_size).err(), refused(FORMAT));
    assert_eq!(stored(&key), Some(third.clone()));

    // A PUT RECORD OVER THE ROW that breaks a rule is refused, and the row
    // stays as it was.
    for (name, at, value, why) in &bad {
        assert_eq!(put(at, value).err(), refused(why), "{name}, over a row");
        assert_eq!(stored(&key), Some(third.clone()), "{name}");
        assert_eq!(stored(&other_key), None, "{name}");
    }

    // THE REMOVAL OF THE ROW THAT IS THERE: it is gone.
    assert_eq!(
        apply(&|delta| delta.remove(state_delta::NATIVE, &key)),
        Ok([0, 1, 0])
    );
    assert_eq!(stored(&key), None);
    // Where the account has no row: the same refusals, and still none.
    for (name, at, value, why) in &bad {
        assert_eq!(put(at, value).err(), refused(why), "{name}, no row");
        assert_eq!(stored(at), None, "{name}");
    }

    // THE VECTOR FILE, row by row, each as a put record where its key has
    // no row. The table is the key's first two bytes: every key of table
    // 34 is held to this check, whatever follows them. (A key that is not
    // of table 34 is another table's row, or none: not this check's.)
    let (mut taken, mut not_taken) = (0, 0);
    let mut texts = std::collections::BTreeSet::new();
    for case in file["rows"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let at = unhex(case["key"].as_str().unwrap());
        let value = unhex(case["value"].as_str().unwrap());
        if !at.starts_with(&[0, 34]) {
            continue;
        }
        match case["outcome"].as_str().unwrap() {
            "accepted" => {
                assert_eq!(put(&at, &value), Ok([1, 0, 0]), "{name}");
                assert_eq!(stored(&at), Some(value), "{name}");
                assert_eq!(
                    apply(&|delta| delta.remove(state_delta::NATIVE, &at)),
                    Ok([0, 1, 0])
                );
                taken += 1;
            }
            "refused" => {
                let why = case["why"].as_str().unwrap();
                assert_eq!(put(&at, &value).err(), refused(why), "{name}");
                texts.insert(why.to_string());
                not_taken += 1;
            }
            other => panic!("{name}: outcome {other}"),
        }
        assert_eq!(stored(&at), None, "{name}");
    }
    assert_eq!(texts.len(), 7, "a case for each rule: {texts:?}");
    assert!(taken >= 9 && not_taken >= 43, "{taken}, {not_taken}");
}

/// A database that holds a join by deltas that did not finish is opened
/// by the join alone: everything else that opens a database, and the
/// check of the files of the deltas, is refused with one text.
#[test]
fn a_database_with_an_unfinished_join_is_opened_only_by_the_join() {
    let scratch = Scratch::new("join-mark");
    let database = scratch.join("node");
    let config = DatabaseConfig::with_sizes(1 << 28);
    drop(SharedDatabase::open(&database, &config, OpenMode::CreateNew).unwrap());
    let trusted: Checksum256 = [0xAB; 32].into();
    state_deltas::mark_join(&database, Some(&trusted)).unwrap();
    let mark = database.join("join-unfinished");
    assert_eq!(state_deltas::join_mark(&database), mark);
    assert_eq!(
        std::fs::read_to_string(&mark).unwrap(),
        format!("{}\n", "AB".repeat(32))
    );
    const TEXT: &str = "this database holds a join by deltas that did not finish: start with --delta-sync-from to continue it";
    for mode in [OpenMode::ReadOnly, OpenMode::ReadWrite, OpenMode::Resize] {
        let refused = SharedDatabase::open(&database, &config, mode)
            .map(|_| ())
            .unwrap_err()
            .to_string();
        assert_eq!(refused, TEXT);
    }
    let deltas = state_deltas::directory_of(&database);
    assert_eq!(
        psinode_native::state_delta_prune::check(&deltas)
            .map(|_| ())
            .unwrap_err(),
        TEXT
    );
    drop(SharedDatabase::open_to_join(&database, &config, OpenMode::Resize).unwrap());
    // With no trusted head the line is `-`; putting the mark again is no error.
    state_deltas::mark_join(&database, None).unwrap();
    assert_eq!(std::fs::read_to_string(&mark).unwrap(), "-\n");
    state_deltas::unmark_join(&database).unwrap();
    state_deltas::unmark_join(&database).unwrap();
    assert!(!state_deltas::join_is_unfinished(&database));
    drop(SharedDatabase::open(&database, &config, OpenMode::Resize).unwrap());
    assert!(psinode_native::state_delta_prune::check(&deltas).is_ok());
}

#[test]
fn deployment_commitments_are_checked_before_publishing_deltas_and_sets() {
    use psibase::{deployments, BlockHeader, BlockInfo, StatusRow};
    let scratch = Scratch::new("deployment-join");
    let (shared, system) = context(&scratch, OpenMode::CreateNew);
    let writer = shared.create_writer();
    // `root` is the head's, `after` the root of the header that names the
    // delta, `row` what the state's root row says.
    let make = |root: Option<Checksum256>, after: Option<Checksum256>, row: Option<Checksum256>| {
        let mut delta = state_delta::Writer::new(2, 2);
        let header = BlockHeader {
            blockNum: 2,
            deploymentRoot: root,
            ..Default::default()
        };
        let head = BlockInfo::new(header.clone());
        let next = BlockHeader {
            blockNum: 3,
            previous: head.blockId,
            deploymentRoot: after,
            ..Default::default()
        };
        let status = StatusRow {
            chainId: head.blockId,
            current: next.clone(),
            head: Some(head),
            consensus: Default::default(),
            debug: None,
        };
        delta.put(
            state_delta::NATIVE,
            &psio::to_key(&status.key()),
            &psio::to_pssz(&status),
        );
        if let Some(hash) = row {
            let mut link = vec![0; 9];
            link.extend_from_slice(&hash);
            delta.put(
                state_delta::NATIVE,
                &[0, deployments::TABLE as u8, 0],
                &link,
            );
        }
        let bytes = delta.finish();
        let mut next = next;
        next.previousDelta = Some(state_delta::reference(&bytes));
        (bytes, next)
    };
    const NO_ROOT: &str = "the header has no deploymentRoot";
    // A head whose header names a root the state's tree does not have: no
    // root row, or another root.
    for row in [None, Some([8; 32])] {
        let (bytes, next) = make(Some([7; 32]), Some([7; 32]), row);
        for err in [
            state_deltas::apply_block_delta(&system, &writer, &bytes, &next, None).err(),
            state_deltas::apply_set(&system, &writer, &[&bytes], 2).err(),
        ] {
            let message = err.expect("invalid deployment state accepted").to_string();
            assert!(
                message.contains("deployment directory disagrees"),
                "{message}"
            );
            assert!(state_of(&shared, &shared.get_head()).is_empty());
        }
    }
    // A head whose header has no root, with a tree in the state or
    // without: no state is taken under such a header, by a delta or a set.
    // The header that names the delta has a root here, so that it is the
    // head's own header that is refused.
    for row in [None, Some([9; 32])] {
        let (bytes, next) = make(None, Some(deployments::empty()), row);
        // (each call is judged before the next is made)
        let refused = |what: &str, err: Option<String>| {
            let message =
                err.unwrap_or_else(|| panic!("{what}: a state whose head has no root was taken"));
            assert!(message.contains(NO_ROOT), "{what}: {message}");
            assert!(state_of(&shared, &shared.get_head()).is_empty(), "{what}");
        };
        refused(
            "a delta",
            state_deltas::apply_block_delta(&system, &writer, &bytes, &next, None)
                .err()
                .map(|e| e.to_string()),
        );
        refused(
            "a set",
            state_deltas::apply_set(&system, &writer, &[&bytes], 2)
                .err()
                .map(|e| e.to_string()),
        );
    }
    // The header of the block after, which names the delta: the same
    // rule, for one delta and for a set that comes with its last delta.
    let (bytes, mut next) = make(Some(deployments::empty()), Some(deployments::empty()), None);
    next.deploymentRoot = None;
    let err = state_deltas::apply_block_delta(&system, &writer, &bytes, &next, None)
        .err()
        .expect("a delta named by a header without the root was taken");
    assert!(err.to_string().contains(NO_ROOT), "{err}");
    assert!(state_of(&shared, &shared.get_head()).is_empty());
    let err = state_deltas::apply_set_with_head_delta(
        &system,
        &writer,
        &[&bytes],
        2,
        &state_deltas::HeadDelta {
            bytes: &bytes,
            next_header: &next,
            store: None,
        },
    )
    .err()
    .expect("a set named by a header without the root was taken");
    assert!(err.to_string().contains(NO_ROOT), "{err}");
    assert!(state_of(&shared, &shared.get_head()).is_empty());
    next.deploymentRoot = Some([1; 32]);
    state_deltas::apply_block_delta(&system, &writer, &bytes, &next, None).unwrap();
}

/// The status row (native table 1) in a delta a joiner applies is never
/// removed (gofractally/psibase#3430). The node writes the row where
/// every block ends, so the delta of no block has its removal; and a
/// service does not remove the row in a block
/// (`tests/replaced_change.rs`, `a_service_does_not_remove_the_status_row`).
/// A delta that removes it is one no block could have left, and it is
/// refused as the removal of a row the node alone writes is. A put of the
/// row is held to its form and its key, as before; a row at another key
/// of the table is no row of the table, and a removal there is taken as
/// a block takes it.
#[test]
fn a_delta_does_not_remove_the_status_row() {
    let mut node = Node::new("status-row-in-a-delta");
    node.produce(Vec::new());
    let apply = |records: &dyn Fn(&mut state_delta::Writer)| -> Result<[u64; 3], String> {
        let mut delta = state_delta::Writer::new(3, 3);
        records(&mut delta);
        let bytes = delta.finish();
        let writer = node.shared.create_writer();
        let database = Database::new(node.shared.clone(), node.shared.get_head());
        let _session = database.start_write(writer.clone()).unwrap();
        state_deltas::apply(&database, &bytes)
            .map(|applied| applied.records)
            .map_err(|e| e.to_string())
    };
    let key = psio::to_key(&psibase::status_key());
    let row = {
        let database = Database::new(node.shared.clone(), node.shared.get_head());
        let _session = database.start_read().unwrap();
        database
            .kv_get_raw(psibase::DbId::Native, &key)
            .unwrap()
            .expect("the status row of a chain that has made blocks")
    };
    // The row as the state has it: a put of it is taken.
    assert_eq!(
        apply(&|delta| delta.put(state_delta::NATIVE, &key, &row)),
        Ok([1, 0, 0])
    );
    // Its removal is not.
    assert_eq!(
        apply(&|delta| delta.remove(state_delta::NATIVE, &key)).unwrap_err(),
        "state delta: native table 1: Unrecognized key in nativeConstrained"
    );
    // A put at another key of the table is refused as before, by the key.
    let mut longer = key.clone();
    longer.push(0);
    assert_eq!(
        apply(&|delta| delta.put(state_delta::NATIVE, &longer, &row)).unwrap_err(),
        "state delta: native table 1: StatusRow has incorrect key"
    );
    // A removal there is taken, as a block takes it: it is the row's own
    // key that is never removed, not the table (a block's removal of a
    // row that never was leaves a remove record, and a joiner takes the
    // delta of every block its chain took).
    assert_eq!(
        apply(&|delta| delta.remove(state_delta::NATIVE, &longer)),
        Ok([0, 1, 0])
    );
}
