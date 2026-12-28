//! A node that joins by state deltas, on real block contexts and real
//! fork databases (`src/delta_sync.rs`, `Join`; `src/delta_stream.rs`,
//! `serve`; `doc/consensus/state-deltas.md`, section 12, "In the node"):
//! a producer that merges its deltas into sets, the messages its stream
//! gives a joiner, and joiners that take them: whole, stopped after any
//! message and taken up again, with a wrong trusted block, with a
//! corrupted message, and from a state that is far behind.
//!
//! The chain is the one of `psinode-native/tests/state_deltas.rs` made
//! longer: a `transact` that writes and removes the rows each
//! transaction names. The merge parameters are small (a fan-out of 4, a
//! lowest level of 1: a checkpoint every 4 blocks), so the set a joiner
//! takes has a base that moved and deltas after it.

use psibase::{
    AccountNumber, Action, BlockTime, Checksum256, CodeRow, GenesisActionData, GenesisService,
    SignedBlock, SignedTransaction, Tapos, Transaction,
};
use psinode::delta_stream::{
    self, Request, FRAME_CHUNK, FRAME_DELTA, FRAME_END, FRAME_ERROR, FRAME_SET,
};
use psinode::delta_sync::{Batch, Join, JoinOptions, Progress};
use psinode_native::db::{ConstRevisionPtr, Database, SharedDatabase};
use psinode_native::fork_db::ForkDb;
use psinode_native::state_delta;
use psinode_native::state_delta_merger::{
    block_delta_by_number, merged_directory, sets_directory, state_file,
};
use psinode_native::state_delta_set::{schedule_file, Merger, Params};
use psinode_native::state_deltas::{self, StateDeltas};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

/// As in `psinode-native/tests/state_deltas.rs`: runs the script a
/// transaction carries after the marker `DLT!` on the `service` database.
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
    Put(Vec<u8>, Vec<u8>),
    Remove(Vec<u8>),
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

const PARAMS: Params = Params {
    fan_out: 4,
    lowest_level: 1,
    rate: 1_500_000,
};

fn config() -> DatabaseConfig {
    DatabaseConfig::with_sizes(1 << 28)
}

/// A node: a store, a fork database, state deltas kept as files, and the
/// merges a merge thread would make, made here when the test says so.
struct Node {
    shared: SharedDatabase,
    system_context: Rc<SystemContext>,
    db: ForkDb,
    merger: Merger,
}

fn merger_at(shared: &SharedDatabase) -> Merger {
    let deltas = state_deltas::directory_of(&shared.directory());
    Merger::open(
        PARAMS,
        &merged_directory(&deltas),
        Some(&sets_directory(&deltas)),
        Some(&state_file(&deltas)),
    )
    .unwrap()
}

impl Node {
    fn open(directory: &Path, mode: OpenMode) -> Node {
        let shared = SharedDatabase::open(directory, &config(), mode).unwrap();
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
        let mut db = ForkDb::new(system_context.clone()).unwrap();
        db.set_term(1);
        let merger = merger_at(&shared);
        Node {
            shared,
            system_context,
            db,
            merger,
        }
    }
    fn deltas_directory(&self) -> PathBuf {
        state_deltas::directory_of(&self.shared.directory())
    }
    fn head(&self) -> Checksum256 {
        *self.db.get_head_state().block_id()
    }
    fn head_num(&self) -> u32 {
        self.db.get_head_state().block_num()
    }
    fn state(&self) -> State {
        state_of(&self.shared, &self.db.get_head_revision())
    }
    /// The merge thread's work up to the head: every checkpoint at or
    /// below it, and every decided merge.
    fn merge(&mut self) {
        self.system_context
            .state_deltas
            .borrow()
            .clone()
            .unwrap()
            .finish()
            .unwrap();
        let directory = self.deltas_directory();
        while self.merger.schedule.next_checkpoint() <= self.head_num() as u64 {
            let checkpoint = self.merger.schedule.next_checkpoint() as u32;
            let mut block_delta = |number: u32| -> Result<Vec<u8>, String> {
                let path = block_delta_by_number(&directory, number)
                    .ok_or(format!("no delta of block {number}"))?;
                std::fs::read(&path).map_err(|e| e.to_string())
            };
            self.merger
                .checkpoint(checkpoint, &mut block_delta)
                .unwrap();
            while self.merger.work(usize::MAX).unwrap() {}
        }
    }
    fn produce(&mut self, transactions: Vec<SignedTransaction>) -> SignedBlock {
        let head = self.head_num();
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
        let block = (*stored.block).clone();
        self.merge();
        block
    }
    fn receive(&mut self, block: &SignedBlock) -> Result<(), String> {
        self.db
            .insert_block(block.clone())
            .map_err(|e| e.to_string())?;
        self.db
            .async_switch_fork(&mut |_, _| Ok(()))
            .map_err(|e| e.to_string())?;
        if self.head() != psibase::block_id(&block.block.header) {
            return Err("the block did not become the head".to_string());
        }
        self.merge();
        Ok(())
    }
    /// The set's block at each checkpoint this node has done.
    fn sets(&self) -> BTreeMap<u32, Vec<u8>> {
        let mut out = BTreeMap::new();
        for file in std::fs::read_dir(sets_directory(&self.deltas_directory()))
            .unwrap()
            .flatten()
        {
            let name = file.file_name().to_string_lossy().into_owned();
            if let Some(digits) = name.strip_suffix(".set") {
                out.insert(
                    u32::from_str_radix(digits, 16).unwrap(),
                    std::fs::read(file.path()).unwrap(),
                );
            }
        }
        out
    }
    /// Every message the stream gives a joiner that sends `request`.
    fn serve(&self, request: &Request) -> Vec<Vec<u8>> {
        let frames = RefCell::new(Vec::new());
        delta_stream::serve(
            &self.shared,
            &self.deltas_directory(),
            request,
            &|frame| {
                frames.borrow_mut().push(frame);
                true
            },
            Duration::ZERO,
        );
        frames.into_inner()
    }
}

/// What the transactions of block `n` do (blocks 3 and on).
fn transactions(n: u32) -> Vec<SignedTransaction> {
    let balance = |amount: u64| {
        let mut row = vec![0x11u8; 40];
        row[8..16].copy_from_slice(&amount.to_le_bytes());
        row
    };
    let key = |i: u32| format!("row{i:03}").into_bytes();
    let mut out = Vec::new();
    if n == 3 {
        // over 2 MiB, so that the base is a file of several chunks
        out.push(script(
            1000,
            &(0..24)
                .map(|i| Op::Fill(format!("big{i:02}").into_bytes(), 100_000, i as u8 + 1))
                .collect::<Vec<_>>(),
        ));
    }
    // a balance that changes every block (a part record), a row that is
    // new, a row of three blocks ago removed, a large row written again
    out.push(script(
        n,
        &[
            Op::Put(b"alice".to_vec(), balance(1000 - n as u64)),
            Op::Put(b"bob".to_vec(), balance(n as u64)),
            Op::Put(key(n), vec![n as u8; 30 + (n % 7) as usize]),
            Op::Remove(key(n.wrapping_sub(3))),
        ],
    ));
    if n > 3 {
        out.push(script(
            2000 + n,
            &[Op::Fill(
                format!("big{:02}", n % 24).into_bytes(),
                100_000,
                n as u8,
            )],
        ));
    }
    if n % 6 == 0 {
        // a block's own transaction only
        out.clear();
    }
    out
}

/// A producer with a chain up to block `last`, its blocks (the first is
/// block 2) and the state after each.
struct Chain {
    _scratch: tempfile::TempDir,
    node: Node,
    blocks: Vec<SignedBlock>,
    states: Vec<State>,
}

impl Chain {
    fn new(last: u32) -> Chain {
        let scratch = tempfile::tempdir().unwrap();
        let mut node = Node::open(&scratch.path().join("node"), OpenMode::CreateNew);
        let mut chain_blocks = vec![node.produce(Vec::new())];
        let mut states = vec![node.state()];
        for n in 3..=last {
            chain_blocks.push(node.produce(transactions(n)));
            states.push(node.state());
        }
        Chain {
            _scratch: scratch,
            node,
            blocks: chain_blocks,
            states,
        }
    }
    fn block(&self, n: u32) -> &SignedBlock {
        &self.blocks[n as usize - 2]
    }
    fn id(&self, n: u32) -> Checksum256 {
        psibase::block_id(&self.block(n).block.header)
    }
    fn state(&self, n: u32) -> &State {
        &self.states[n as usize - 2]
    }
    fn extend(&mut self, to: u32) {
        for n in self.node.head_num() + 1..=to {
            self.blocks.push(self.node.produce(transactions(n)));
            self.states.push(self.node.state());
        }
    }
}

fn options(trusted: Checksum256, batch: usize) -> JoinOptions {
    JoinOptions {
        from_set: true,
        trusted_head: Some(trusted),
        batch: Batch {
            deltas: batch,
            bytes: 8 << 20,
        },
        attested: None,
        set_before: None,
    }
}

/// Feeds `frames` to `join` until it needs no more or `stop_after` of
/// them were given. `Ok(true)`: the join needs no more.
fn feed(
    join: &mut Join,
    frames: &[Vec<u8>],
    stop_after: usize,
    events: &mut Vec<Progress>,
) -> Result<bool, String> {
    for frame in frames.iter().take(stop_after) {
        if join.frame(frame, &mut |event| events.push(event))? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The state and the head of the database at `directory`, which nothing
/// has open.
fn stored(directory: &Path) -> (Option<(u32, Checksum256)>, State) {
    // (as the join opens it: a join that was stopped part way has left
    // its mark, and nothing else opens such a database)
    let shared = SharedDatabase::open_to_join(directory, &config(), OpenMode::ReadWrite).unwrap();
    let head = shared.get_head();
    let state = state_of(&shared, &head);
    let database = Database::new(shared.clone(), head);
    let _reading = database.start_read().unwrap();
    let status = database
        .kv_get::<psibase::StatusRow, _>(psibase::StatusRow::DB, &psibase::status_key())
        .unwrap();
    (
        status
            .and_then(|status| status.head)
            .map(|head| (head.header.blockNum, head.blockId)),
        state,
    )
}

/// A whole join of the database at `directory` from `chain`, up to the
/// block before `trusted`.
fn join_whole(
    chain: &Chain,
    directory: &Path,
    trusted: u32,
    batch: usize,
) -> (psinode::delta_sync::Synced, Vec<Progress>) {
    let mut join = Join::open(directory, &config(), options(chain.id(trusted), batch)).unwrap();
    let frames = chain.node.serve(&join.request());
    let mut events = Vec::new();
    assert!(
        feed(&mut join, &frames, usize::MAX, &mut events).unwrap(),
        "the join ends at the trusted block"
    );
    (join.finish(&mut Vec::new()).unwrap(), events)
}

/// The joined database as a node: it runs the chain's blocks from
/// `from` on, has the chain's state after each, and merging on from the
/// schedule it has it makes the chain's set at every later checkpoint.
fn runs_on(chain: &Chain, directory: &Path, from: u32) {
    let mut node = Node::open(directory, OpenMode::ReadWrite);
    assert_eq!(node.head(), chain.id(from - 1));
    for n in from..=chain.node.head_num() {
        node.receive(chain.block(n))
            .unwrap_or_else(|e| panic!("block {n}: {e}"));
        assert_eq!(&node.state(), chain.state(n), "after block {n}");
    }
    let (ours, theirs) = (node.sets(), chain.node.sets());
    let later: Vec<u32> = ours
        .keys()
        .copied()
        .filter(|checkpoint| *checkpoint >= from)
        .collect();
    assert!(
        !later.is_empty(),
        "the node made a set after it joined: {:?}",
        ours.keys()
    );
    for (checkpoint, block) in &ours {
        assert_eq!(
            Some(block),
            theirs.get(checkpoint),
            "the set at block {checkpoint}"
        );
    }
    assert_eq!(
        std::fs::read(state_file(&node.deltas_directory())).unwrap(),
        std::fs::read(state_file(&chain.node.deltas_directory())).unwrap(),
        "the merge state after the same checkpoints"
    );
}

#[test]
fn a_node_joins_from_a_set_and_the_tail_up_to_the_trusted_block_and_goes_on() {
    let mut chain = Chain::new(30);
    let sets = chain.node.sets();
    // the producer's sets came to have a base and deltas after it
    assert!(sets.len() >= 6, "{:?}", sets.keys());
    let trusted = 26;
    let scratch = tempfile::tempdir().unwrap();
    let directory = scratch.path().join("node");
    {
        let join = Join::open(&directory, &config(), options(chain.id(trusted), 3)).unwrap();
        // an empty database asks for a set from before the trusted block
        assert_eq!(
            join.request(),
            Request {
                after: 1,
                id: None,
                set: true,
                before: Some(trusted)
            }
        );
        assert_eq!(
            Request::from_text(&join.request().to_text()).unwrap(),
            join.request()
        );
        assert_eq!(join.head(), None);
    }
    let (synced, events) = join_whole(&chain, &directory, trusted, 3);
    // the newest set below block 26 is the one at block 23 (the producer
    // is at block 30 and has newer ones)
    let set = synced.set.as_ref().expect("a set");
    assert_eq!(set.checkpoint, 23);
    assert_eq!(set.id, psibase::sha256(&sets[&23]));
    assert!(set.deltas >= 2 && set.bytes > 2 << 20, "{set:?}");
    assert_eq!(synced.head, Some((trusted - 1, chain.id(trusted - 1))));
    // blocks 24 and 25 by their own deltas; block 23's was kept, not applied
    assert_eq!(synced.deltas, 2);
    assert!(matches!(
        events.first(),
        Some(Progress::Set { checkpoint: 23, .. })
    ));
    assert!(events
        .iter()
        .any(|event| matches!(event, Progress::SetApplied { checkpoint: 23 })));
    assert!(matches!(
        events.last(),
        Some(Progress::Group {
            head: 25,
            deltas: 2
        })
    ));

    let (head, state) = stored(&directory);
    assert_eq!(head, Some((trusted - 1, chain.id(trusted - 1))));
    assert_eq!(&state, chain.state(trusted - 1));
    // the schedule it was given is the producer's at that checkpoint, and
    // the set's block is kept
    let deltas = state_deltas::directory_of(&directory.join("state"));
    let theirs = sets_directory(&chain.node.deltas_directory());
    assert_eq!(
        std::fs::read(schedule_file(&sets_directory(&deltas), 23)).unwrap(),
        std::fs::read(schedule_file(&theirs, 23)).unwrap()
    );
    assert_eq!(
        std::fs::read(sets_directory(&deltas).join("00000017.set")).unwrap(),
        sets[&23]
    );
    // a join that is run again has nothing to ask for but what follows its head
    {
        let join = Join::open(&directory, &config(), options(chain.id(trusted), 3)).unwrap();
        assert_eq!(
            join.request(),
            Request {
                after: 25,
                id: Some(chain.id(25)),
                set: false,
                before: None
            }
        );
    }
    // The node: it names the delta of its head (block 26 is held to it),
    // runs the blocks from the trusted one, and merges on.
    chain.extend(40);
    runs_on(&chain, &directory, trusted);
}

#[test]
fn a_join_stopped_after_any_message_is_taken_up_and_ends_the_same() {
    let chain = Chain::new(30);
    let trusted = 30;
    let whole = chain.node.serve(&Request {
        after: 1,
        id: None,
        set: true,
        before: Some(trusted),
    });
    // the set at block 27: its block, chunks of two deltas or more, then block deltas
    assert_eq!(whole[0][0], FRAME_SET);
    let chunks = whole.iter().filter(|frame| frame[0] == FRAME_CHUNK).count();
    assert!(chunks >= 4, "{chunks} chunks");
    assert!(whole.iter().filter(|frame| frame[0] == FRAME_DELTA).count() >= 3);
    let mut stopped_in = BTreeMap::new();
    for stop in 0..whole.len() {
        let scratch = tempfile::tempdir().unwrap();
        let directory = scratch.path().join("node");
        let mut events = Vec::new();
        {
            let mut join =
                Join::open(&directory, &config(), options(chain.id(trusted), 1)).unwrap();
            let done = feed(&mut join, &whole, stop, &mut events).unwrap();
            assert!(
                !done || stop >= whole.len() - 1,
                "stopped after {stop} messages"
            );
            // (dropped here: the join is not finished, as a process that ends)
        }
        let (head, state) = stored(&directory);
        match head {
            // nothing of a set is applied before all of it and the delta of its last block
            None => {
                assert!(state.is_empty(), "stopped after {stop} messages");
                *stopped_in.entry("the set").or_insert(0) += 1;
            }
            Some((number, id)) => {
                assert_eq!(id, chain.id(number));
                assert_eq!(
                    &state,
                    chain.state(number),
                    "stopped after {stop} messages, at block {number}"
                );
                *stopped_in
                    .entry(if number == 27 {
                        "after the set"
                    } else {
                        "the tail"
                    })
                    .or_insert(0) += 1;
            }
        }
        // taken up: what follows the head, and nothing twice (a delta that
        // is not of the block after the head is refused by the store)
        let (synced, _) = join_whole(&chain, &directory, trusted, 1);
        assert_eq!(
            synced.head,
            Some((trusted - 1, chain.id(trusted - 1))),
            "stopped after {stop} messages"
        );
        assert_eq!(synced.set.is_some(), head.is_none());
        let (head, state) = stored(&directory);
        assert_eq!(head, Some((trusted - 1, chain.id(trusted - 1))));
        assert_eq!(
            &state,
            chain.state(trusted - 1),
            "stopped after {stop} messages"
        );
    }
    assert!(
        stopped_in["the set"] >= 5
            && stopped_in.contains_key("after the set")
            && stopped_in.contains_key("the tail"),
        "{stopped_in:?}"
    );
    // One of them goes on as a node: stopped inside the tail.
    let mut chain = chain;
    let scratch = tempfile::tempdir().unwrap();
    let directory = scratch.path().join("node");
    {
        let mut join = Join::open(&directory, &config(), options(chain.id(trusted), 1)).unwrap();
        feed(&mut join, &whole, whole.len() - 2, &mut Vec::new()).unwrap();
    }
    join_whole(&chain, &directory, trusted, 1);
    chain.extend(38);
    runs_on(&chain, &directory, trusted);
}

fn refused(result: Result<bool, String>, what: &str) -> String {
    match result {
        Err(e) if e.contains(what) => e,
        other => panic!("expected an error with {what:?}, got {other:?}"),
    }
}

#[test]
fn a_wrong_trusted_block_is_refused() {
    let chain = Chain::new(30);
    // A block of the trusted block's number that is another block: the
    // stream's header of that number is refused, and the delta it came
    // with (of the block before) is not applied.
    let mut other = chain.id(26);
    other[20] ^= 1;
    let scratch = tempfile::tempdir().unwrap();
    let directory = scratch.path().join("node");
    {
        let mut join = Join::open(&directory, &config(), options(other, 1)).unwrap();
        let frames = chain.node.serve(&join.request());
        let error = refused(
            feed(&mut join, &frames, usize::MAX, &mut Vec::new()),
            "not the trusted block",
        );
        assert!(error.contains("is the peer's word"), "{error}");
    }
    let (head, state) = stored(&directory);
    // (the set at block 23 and the delta of block 24 came before the header of block 26)
    assert_eq!(head, Some((24, chain.id(24))));
    assert_eq!(&state, chain.state(24));

    // The set's own last block is followed by the wrong block: nothing is applied.
    let mut other = chain.id(24);
    other[20] ^= 1;
    let directory = scratch.path().join("at-the-set");
    {
        let mut join = Join::open(&directory, &config(), options(other, 1)).unwrap();
        let frames = chain.node.serve(&join.request());
        refused(
            feed(&mut join, &frames, usize::MAX, &mut Vec::new()),
            "not the trusted block",
        );
    }
    assert_eq!(stored(&directory).0, None);

    // A trusted block the peer's chain does not reach: the stream ends first.
    let mut beyond = chain.id(30);
    beyond[..4].copy_from_slice(&40u32.to_be_bytes());
    let directory = scratch.path().join("beyond");
    let mut join = Join::open(&directory, &config(), options(beyond, 64)).unwrap();
    let frames = chain.node.serve(&join.request());
    assert!(feed(&mut join, &frames, usize::MAX, &mut Vec::new()).unwrap());
    let error = join.finish(&mut Vec::new()).unwrap_err();
    assert!(error.contains("did not reach the trusted block"), "{error}");

    // A set that is not from before the trusted block (a peer that does
    // not heed `before`) is refused before a chunk of it is taken.
    let directory = scratch.path().join("late-set");
    let mut join = Join::open(&directory, &config(), options(chain.id(22), 64)).unwrap();
    let frames = chain.node.serve(&Request {
        after: 1,
        id: None,
        set: true,
        before: None,
    });
    refused(
        feed(&mut join, &frames, usize::MAX, &mut Vec::new()),
        "not below the trusted block",
    );
    drop(join);
    assert_eq!(stored(&directory).0, None);
}

#[test]
fn a_corrupted_message_is_refused_and_nothing_after_the_last_good_delta_is_applied() {
    let mut chain = Chain::new(30);
    let trusted = 30;
    let whole = chain.node.serve(&Request {
        after: 1,
        id: None,
        set: true,
        before: Some(trusted),
    });
    let scratch = tempfile::tempdir().unwrap();
    let spoiled = |at: usize, offset_from_end: usize| {
        let mut frames = whole.clone();
        let len = frames[at].len();
        frames[at][len - offset_from_end] ^= 0x40;
        frames
    };
    let position = |kind: u8, nth: usize| {
        whole
            .iter()
            .enumerate()
            .filter(|(_, frame)| frame[0] == kind)
            .nth(nth)
            .unwrap()
            .0
    };
    let run = |name: &str, frames: &[Vec<u8>], what: &str| -> PathBuf {
        let directory = scratch.path().join(name);
        let mut join = Join::open(&directory, &config(), options(chain.id(trusted), 1)).unwrap();
        refused(feed(&mut join, frames, usize::MAX, &mut Vec::new()), what);
        directory
    };
    // a byte of the set's block
    let mut frames = whole.clone();
    frames[0][45] ^= 1;
    assert_eq!(
        stored(&run("set-block", &frames, "not the one its id names")).0,
        None
    );
    // a byte of a chunk of the base, and of the last chunk of the set
    let directory = run(
        "base",
        &spoiled(position(FRAME_CHUNK, 1), 100),
        "is not the one the set names",
    );
    assert_eq!(stored(&directory).0, None);
    let last_chunk = position(FRAME_DELTA, 0) - 1;
    let directory = run(
        "merged",
        &spoiled(last_chunk, 3),
        "is not the one the set names",
    );
    assert_eq!(stored(&directory).0, None);
    // (the file that failed is not left under the name of a delta)
    let merged = merged_directory(&state_deltas::directory_of(&directory.join("state")));
    assert!(std::fs::read_dir(&merged)
        .unwrap()
        .flatten()
        .all(|file| file.path().extension().is_some_and(|e| e == "delta")));
    // a byte of the delta of the set's last block: the set is not applied
    let directory = run(
        "head-delta",
        &spoiled(position(FRAME_DELTA, 0), 5),
        "not the one the header of the next block names",
    );
    assert_eq!(stored(&directory).0, None);
    // a byte of a block delta of the tail: the database stays at the block before it
    let bad = position(FRAME_DELTA, 2);
    let directory = run(
        "tail",
        &spoiled(bad, 5),
        "not the bytes the header of the next block names",
    );
    let (head, state) = stored(&directory);
    assert_eq!(head, Some((28, chain.id(28))));
    assert_eq!(&state, chain.state(28));
    // the peer ends the stream with an error: what came before it stays
    let mut frames = whole[..bad].to_vec();
    let mut error = vec![FRAME_ERROR];
    error.extend_from_slice(b"this node does not have the state delta of block 29");
    frames.push(error);
    let directory = scratch.path().join("peer-error");
    let mut join = Join::open(&directory, &config(), options(chain.id(trusted), 1)).unwrap();
    assert!(feed(&mut join, &frames, usize::MAX, &mut Vec::new()).unwrap());
    assert_eq!(
        join.finish(&mut Vec::new()).unwrap_err(),
        "this node does not have the state delta of block 29"
    );
    assert_eq!(stored(&directory).0, Some((28, chain.id(28))));
    // ... and from the good stream each of them ends where it should
    for name in ["base", "tail", "peer-error"] {
        let directory = scratch.path().join(name);
        join_whole(&chain, &directory, trusted, 1);
        assert_eq!(&stored(&directory).1, chain.state(trusted - 1), "{name}");
    }
    // (the stream goes on to the peer's head; the joiner stops at the trusted block)
    assert_eq!(whole.last().unwrap()[0], FRAME_END);
    chain.extend(36);
    runs_on(&chain, &scratch.path().join("tail"), trusted);
}

#[test]
fn a_node_that_is_far_behind_takes_the_block_deltas_after_its_head() {
    let mut chain = Chain::new(12);
    // A node that ran every block up to 12 (and merged), and was stopped.
    let scratch = tempfile::tempdir().unwrap();
    let directory = scratch.path().join("node");
    {
        let mut node = Node::open(&directory, OpenMode::CreateNew);
        for n in 2..=12 {
            node.receive(chain.block(n)).unwrap();
        }
        node.system_context
            .state_deltas
            .borrow()
            .clone()
            .unwrap()
            .finish()
            .unwrap();
    }
    chain.extend(40);
    let trusted = 37;
    let mut join = Join::open(&directory, &config(), options(chain.id(trusted), 5)).unwrap();
    // it has a state: no set, the block deltas after its head
    assert_eq!(
        join.request(),
        Request {
            after: 12,
            id: Some(chain.id(12)),
            set: false,
            before: None
        }
    );
    assert_eq!(join.block_id_of(12).unwrap(), Some(chain.id(12)));
    assert_eq!(join.block_id_of(13).unwrap(), None);
    let frames = chain.node.serve(&join.request());
    // (the stream goes on to the peer's head, block 40, and ends)
    assert!(
        frames[..frames.len() - 1]
            .iter()
            .all(|frame| frame[0] == FRAME_DELTA)
            && frames.len() == 28
            && frames[27][0] == FRAME_END
    );
    // stopped part way, then taken up
    assert!(!feed(&mut join, &frames, 11, &mut Vec::new()).unwrap());
    drop(join);
    assert_eq!(stored(&directory).0, Some((22, chain.id(22))));
    let (synced, _) = join_whole(&chain, &directory, trusted, 5);
    assert!(synced.set.is_none());
    assert_eq!(
        (synced.from, synced.head, synced.deltas),
        (Some(22), Some((36, chain.id(36))), 14)
    );
    assert_eq!(&stored(&directory).1, chain.state(36));
    // It runs blocks again, and its merges go on over the blocks it never
    // ran (their deltas are files it was given).
    chain.extend(48);
    runs_on(&chain, &directory, trusted);

    // A node whose head is not a block of the peer's chain is told so.
    let other = tempfile::tempdir().unwrap();
    let other_directory = other.path().join("node");
    let ours = {
        let mut node = Node::open(&other_directory, OpenMode::CreateNew);
        for n in 2..=8 {
            node.receive(chain.block(n)).unwrap();
        }
        // (its own block 9: another block than the chain's)
        let block = node.produce(vec![script(9000, &[Op::Put(b"fork".to_vec(), vec![1; 8])])]);
        node.system_context
            .state_deltas
            .borrow()
            .clone()
            .unwrap()
            .finish()
            .unwrap();
        psibase::block_id(&block.block.header)
    };
    assert_ne!(ours, chain.id(9));
    let mut join = Join::open(&other_directory, &config(), options(chain.id(trusted), 5)).unwrap();
    let frames = chain.node.serve(&join.request());
    assert_eq!(frames.len(), 1);
    assert!(feed(&mut join, &frames, usize::MAX, &mut Vec::new()).unwrap());
    let error = join.finish(&mut Vec::new()).unwrap_err();
    assert_eq!(
        error,
        "block 9 of this node's chain is not the block the joiner is at"
    );
    // A peer that sends the deltas all the same: the first is of a block
    // that does not build on this node's head, and is refused.
    let mut join = Join::open(&other_directory, &config(), options(chain.id(trusted), 1)).unwrap();
    let frames = chain.node.serve(&Request {
        after: 9,
        id: Some(chain.id(9)),
        set: false,
        before: None,
    });
    refused(
        feed(&mut join, &frames, usize::MAX, &mut Vec::new()),
        "does not build on this node's head",
    );
    drop(join);
    assert_eq!(stored(&other_directory).0, Some((9, ours)));
}

/// A join that asks for a set from before a block (the set at that block
/// was refused) takes no set that is not below it: a node that does not
/// heed `before` would give the refused one again, and the join would
/// take it whole and ask again, for ever.
#[test]
fn a_set_that_is_not_below_the_block_asked_for_is_refused() {
    let chain = Chain::new(30);
    let trusted = 26;
    let scratch = tempfile::tempdir().unwrap();
    let directory = scratch.path().join("node");
    // What a node gives that is asked for its newest set below block 26:
    // the set at block 23.
    let first = Join::open(&directory, &config(), options(chain.id(trusted), 3)).unwrap();
    let given = chain.node.serve(&first.request());
    drop(first);
    assert_eq!(given[0][0], FRAME_SET);
    assert_eq!(u32::from_le_bytes(given[0][1..5].try_into().unwrap()), 23);
    for before in [23, 20] {
        let asks = JoinOptions {
            set_before: Some(before),
            ..options(chain.id(trusted), 3)
        };
        let mut join = Join::open(&directory, &config(), asks).unwrap();
        assert_eq!(join.request().before, Some(before));
        let error = feed(&mut join, &given, usize::MAX, &mut Vec::new()).unwrap_err();
        assert_eq!(
            error,
            format!("the delta set is at block 23, which is not below block {before}, where a set was asked for from before: nothing of it is applied")
        );
        drop(join);
        assert_eq!(stored(&directory).0, None);
        assert!(
            !state_deltas::join_is_unfinished(&directory),
            "nothing was applied: no mark"
        );
        let merged = merged_directory(&state_deltas::directory_of(&directory.join("state")));
        assert!(
            !merged.exists() || std::fs::read_dir(&merged).unwrap().next().is_none(),
            "nothing of the set was taken"
        );
    }
    // The node that heeds it gives an older set, and that one is taken.
    let asks = JoinOptions {
        set_before: Some(23),
        ..options(chain.id(trusted), 3)
    };
    let mut join = Join::open(&directory, &config(), asks).unwrap();
    let frames = chain.node.serve(&join.request());
    assert!(u32::from_le_bytes(frames[0][1..5].try_into().unwrap()) < 23);
    assert!(feed(&mut join, &frames, usize::MAX, &mut Vec::new()).unwrap());
    assert_eq!(
        join.finish(&mut Vec::new()).unwrap().head,
        Some((trusted - 1, chain.id(trusted - 1)))
    );
}

/// A joiner that asks for a set from before a node's oldest one is told
/// the true reason: the node has removed nothing, it has no older set.
#[test]
fn a_node_asked_for_a_set_before_its_oldest_says_it_has_none() {
    let chain = Chain::new(30);
    let oldest = *chain.node.sets().keys().next().unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let directory = scratch.path().join("node");
    let asks = JoinOptions {
        set_before: Some(oldest),
        ..options(chain.id(26), 3)
    };
    let join = Join::open(&directory, &config(), asks).unwrap();
    let frames = chain.node.serve(&join.request());
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0][0], psinode::delta_stream::FRAME_ERROR);
    assert_eq!(
        String::from_utf8_lossy(&frames[0][1..]),
        format!(
            "this node has no delta set below block {oldest}: its oldest is the one at block {oldest}, and it has removed none since it started. There is no older set to join from here"
        )
    );
}

// ---- the case both nodes run (the C++ test chain's sets and deltas) ----

/// The file of the shared case: where the C++ side commits it, or the
/// file `PSIBASE_JOIN_FALLBACK_VECTOR` names.
fn fallback_vector() -> Option<serde_json::Value> {
    let path = std::env::var_os("PSIBASE_JOIN_FALLBACK_VECTOR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../doc/consensus/vectors/join-fallback.json")
        });
    let text = std::fs::read_to_string(&path).ok()?;
    Some(serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
}

/// The hash of a state as the vector has it: every row of `native` and
/// then of `service` in key order, each as 8 bytes of the database (2 for
/// native, 0 for service: the C++ numbers), 8 of the key's length, the
/// key, 8 of the value's length, the value; the numbers little-endian.
fn vector_state_hash(state: &State) -> (usize, String) {
    let mut bytes = Vec::new();
    for (database, theirs) in [(state_delta::NATIVE, 2u64), (state_delta::SERVICE, 0u64)] {
        for ((_, key), value) in state.iter().filter(|((db, _), _)| *db == database) {
            bytes.extend_from_slice(&theirs.to_le_bytes());
            bytes.extend_from_slice(&(key.len() as u64).to_le_bytes());
            bytes.extend_from_slice(key);
            bytes.extend_from_slice(&(value.len() as u64).to_le_bytes());
            bytes.extend_from_slice(value);
        }
    }
    (
        state.len(),
        psio::hex::to_hex(psibase::sha256(&bytes)).to_lowercase(),
    )
}

/// The case the C++ node's tests run too ("delta join: a joiner given a
/// set within a change of consensus takes the newest set before it"),
/// from the messages a C++ test chain's node gave: sets at blocks 27, 31
/// and 35, of which 31 and 35 are within a change of consensus; the
/// trusted block is 38. The joiner is given nothing but the trusted id
/// and, for each request it makes, the stream's messages in answer. It
/// must make the same requests, refuse the same sets with the same
/// words after the same number of messages, and end at the same head
/// with the same state. A refused set leaves nothing behind.
#[test]
// Waits for the test of the node program written in C++ to write join-fallback.json again:
// its status row holds claims of the form before a claim named its code by the whole
// hash, and its code rows are of the form before a row stated its code's size
// (gofractally/psibase#3275). Remove this mark when the test passes: a pass is red.
#[should_panic(expected = "state delta: native table 1: StatusRow has invalid format")]
fn the_fallback_case_both_nodes_run() {
    let Some(vector) = fallback_vector() else {
        eprintln!("the_fallback_case_both_nodes_run: no vector (doc/consensus/vectors/join-fallback.json, or PSIBASE_JOIN_FALLBACK_VECTOR): not run");
        return;
    };
    let unhex = |text: &str| psio::hex::from_hex(text).unwrap();
    let trusted: Checksum256 = unhex(vector["trusted"].as_str().unwrap())
        .try_into()
        .unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let directory = scratch.path().join("node");
    let store = state_deltas::directory_of(&directory.join("state"));
    let mut set_before = None;
    let mut ended = None;
    let steps = vector["steps"].as_array().unwrap();
    for (index, step) in steps.iter().enumerate() {
        let asks = JoinOptions {
            set_before,
            ..options(trusted, 64)
        };
        let mut join = Join::open(&directory, &config(), asks).unwrap();
        assert_eq!(
            join.request().to_text(),
            step["request"].as_str().unwrap(),
            "the request of step {index}"
        );
        let frames: Vec<Vec<u8>> = step["frames"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| unhex(f.as_str().unwrap()))
            .collect();
        let taken = step["taken"].as_u64().unwrap() as usize;
        let mut outcome = Ok(false);
        let mut fed = 0;
        for frame in &frames {
            fed += 1;
            outcome = join.frame(frame, &mut |_| {});
            if !matches!(outcome, Ok(false)) {
                break;
            }
        }
        // (`taken`: the messages it took before the one it refused, or
        // those it needed to end)
        let took = if outcome.is_err() { fed - 1 } else { fed };
        assert_eq!(
            took, taken,
            "step {index}: how many messages it took ({outcome:?})"
        );
        match step["refused"].as_str() {
            Some(words) => {
                assert_eq!(outcome.clone().unwrap_err(), words, "step {index}");
                let checkpoint = join.within_change.expect("refused as within a change");
                drop(join);
                // Nothing of the refused set is left: no state, no mark,
                // no schedule, no file of a delta.
                assert_eq!(stored(&directory).0, None);
                assert!(!state_deltas::join_is_unfinished(&directory));
                let sets = sets_directory(&store);
                let left = |directory: &Path| -> Vec<String> {
                    std::fs::read_dir(directory)
                        .map(|files| {
                            files
                                .flatten()
                                .map(|f| f.file_name().to_string_lossy().into_owned())
                                .collect()
                        })
                        .unwrap_or_default()
                };
                assert_eq!(
                    left(&sets),
                    Vec::<String>::new(),
                    "step {index}: the sets directory"
                );
                assert_eq!(
                    left(&merged_directory(&store)),
                    Vec::<String>::new(),
                    "step {index}: the merged deltas"
                );
                assert!(
                    !state_file(&store).exists(),
                    "step {index}: the merge state"
                );
                set_before = Some(checkpoint);
            }
            None => {
                assert_eq!(outcome, Ok(true), "step {index}: the join needs no more");
                ended = Some(join.finish(&mut Vec::new()).unwrap());
            }
        }
    }
    let synced = ended.expect("the last step joins");
    let head = synced.head.expect("a head");
    assert_eq!(head.0 as u64, vector["head"]["number"].as_u64().unwrap());
    assert_eq!(
        psio::hex::to_hex(head.1).to_lowercase(),
        vector["head"]["id"].as_str().unwrap()
    );
    let (found, state) = stored(&directory);
    assert_eq!(found, Some(head));
    let (rows, hash) = vector_state_hash(&state);
    assert_eq!(rows as u64, vector["state"]["rows"].as_u64().unwrap());
    assert_eq!(hash, vector["state"]["sha256"].as_str().unwrap());
    // What it would give a joiner that asks: the set it joined from, and
    // nothing of the two it refused.
    let kept: Vec<u32> = psinode_native::state_delta_prune::kept_schedules(&sets_directory(&store))
        .keys()
        .copied()
        .collect();
    assert_eq!(kept, vec![synced.set.as_ref().expect("a set").checkpoint]);
    assert!(!state_deltas::join_is_unfinished(&directory));
}
