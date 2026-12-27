//! THE STORE'S HEAD MOVES LAST (gofractally/psibase#3434). A node that
//! finishes a block it produced does several things that can fail: it
//! writes the block's end, makes the state of the block's header (the
//! producers and the verify services in force after it, which writes rows
//! of its own), and reads the block's proof back. Only when all of them
//! have passed does the store's head become the new block, and then the
//! fork database's.
//!
//! WHAT WAS WRONG: the store's head moved right after the block's end, and
//! the header's state was made after that. When that step failed,
//! `finish_block` gave no block and the fork database stayed on the block
//! before, but the store said the head was the block the fork database had
//! refused, and a node started again on that store took it for its head.
//!
//! HOW THE STEP IS MADE TO FAIL HERE: by a test's fault at the place
//! `produce-state` (`fork_db::store_fault`, the feature `test-faults`,
//! which the build's test run of the node turns on). REAL INPUTS REACHED
//! THE STEP until the rules of gofractally/psibase#3430, which are in
//! this tree: a service's put of the status row that wrote the number of
//! the block being built, so that the block's end announced a change
//! while one was pending (seen by a run before those rules: no block was
//! produced, the fork database stayed on block 3, and the store's head
//! was block 4); and a first block whose change listed a verify service
//! the state did not have. Those rules refuse both where the service
//! writes them, and no other input is known, so the fault place is the
//! test's way in. What is left is the store itself failing under that
//! step's own writes, which is what the fault stands in for.
//!
//! WHAT THE TEST READS: the head the store has published to the process
//! (`SharedDatabase::get_head`), which is what a fork database made anew
//! in the same process starts on. It does not open the store again, so
//! it does not see the one window in which that head and the head's row
//! differ: a failure inside the store's own move, after the row is
//! committed (`fork_db.rs`, `finish_block`, "ONE STEP THAT CAN FAIL IS
//! INSIDE IT"), which is left as it is.
//!
//! THE PROOF'S READ is the other step that used to come after the move,
//! and after the fork database's head had moved too: a read that failed
//! left both heads on the block, gave no block, and left the fork
//! database's head a block not among the blocks it holds. It has its own
//! place, `produce-proof`, and its own test.
//!
//! The two tests run one at a time (a lock): the fault is the process's,
//! not the thread's, and any block finished beside it would take it.
#![cfg(feature = "test-faults")]

mod common;

use common::Scratch;
use psibase::{
    AccountNumber, Action, BlockTime, CodeRow, GenesisActionData, GenesisService,
    SignedTransaction, StatusRow, Transaction,
};
use psinode_native::db::{Database, SharedDatabase};
use psinode_native::fork_db::{store_fault, ForkDb};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::rc::Rc;
use std::sync::Mutex;

/// One test of this file at a time: an armed fault is the process's.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// A `transact` that accepts every call and does nothing.
const TRANSACT_WAT: &str = r#"
(module
  (memory 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32))
  (func (export "processTransaction") (param i32 i32)))
"#;

struct Node {
    _scratch: Scratch,
    system_context: Rc<SystemContext>,
    shared: SharedDatabase,
    chain: ForkDb,
    time: u32,
}

impl Node {
    /// A node whose chain has its first block (block 2), made by `a`.
    fn new(name: &str) -> Node {
        let scratch = Scratch::new(name);
        let shared = SharedDatabase::open(
            &scratch.join("node"),
            &DatabaseConfig::with_sizes(1 << 27),
            OpenMode::CreateNew,
        )
        .unwrap();
        let system_context = Rc::new(SystemContext::new(
            shared.clone(),
            WasmCache::new(16, None).unwrap(),
        ));
        let chain = ForkDb::new(system_context.clone()).unwrap();
        let mut node = Node {
            _scratch: scratch,
            system_context,
            shared,
            chain,
            time: 1,
        };
        let data = GenesisActionData {
            debug: None,
            memo: String::new(),
            services: vec![GenesisService::of_module(
                psibase::TRANSACTION_SERVICE,
                CodeRow::IS_PRIVILEGED,
                1,
                &wat::parse_str(TRANSACT_WAT).unwrap(),
            )],
        };
        let transaction = Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                rawData: psio::to_pssz(&data),
                ..Default::default()
            }],
            claims: Vec::new(),
        };
        node.start();
        let bc = node.chain.get_block_context().unwrap().clone();
        let (trace, result) = bc.push_transaction(
            SignedTransaction {
                transaction: psio::pssz::Nested::new(&transaction).unwrap(),
                proofs: Vec::new(),
                subjectiveData: None,
            },
            false,
            true,
        );
        result.unwrap_or_else(|e| panic!("genesis: {e}\n{trace}"));
        drop(bc);
        assert_eq!(node.chain.finish_block().unwrap().block_num(), 2);
        node
    }

    /// `a` starts the next block.
    fn start(&mut self) {
        self.time += 1;
        let a: AccountNumber = "a".parse().unwrap();
        self.chain
            .start_block(BlockTime::from_ticks(self.time), a, 0, 2)
            .unwrap();
    }

    /// The number of the head block as the store has it: the head of the
    /// status row of the revision the store names as its head.
    fn stored_head(&self) -> u32 {
        let db = Database::new(self.shared.clone(), self.shared.get_head());
        let _session = db.start_read().unwrap();
        let status: StatusRow = db
            .kv_get(StatusRow::DB, &psibase::status_key())
            .unwrap()
            .unwrap();
        status.head.unwrap().header.blockNum
    }

    /// The head of a fork database made anew on this node's store: what a
    /// node that is started again on it holds.
    fn head_of_a_node_started_again(&self) -> u32 {
        ForkDb::new(self.system_context.clone())
            .unwrap()
            .get_head_state()
            .block_num()
    }
}

/// A BLOCK WHOSE HEADER'S STATE CANNOT BE MADE LEAVES THE STORE WHERE IT
/// WAS. The node produces block 3. Then it builds block 4, and the making
/// of the state of that block's header fails, once for lack of room in
/// the store and once for a failure of the store that is not lack of
/// room. Each time `finish_block` gives no block, and:
///
/// - the fork database's head is block 3, and the head of the store is
///   block 3;
/// - a fork database made anew on that store has block 3 as its head;
/// - (lack of room) the next block the node starts is block 4 again, on
///   block 3, and it is finished and is then the head of both;
/// - (the other failure) the node holds what its store failed under, for
///   the stop.
#[test]
fn a_block_whose_headers_state_is_not_made_leaves_the_stores_head_where_it_was() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    a_step_before_the_move_fails("store-head", "produce-state");
}

/// A BLOCK WHOSE PROOF CANNOT BE READ BACK LEAVES BOTH HEADS WHERE THEY
/// WERE. The same run with the fault where the proof of the finished
/// block is read: no block is produced, the fork database's head and the
/// store's are the block before, a fork database made anew has that head,
/// and the next block builds on it. (When the read came after the fork
/// database's head had moved, both heads were on a block that was never
/// given to the caller.)
#[test]
fn a_block_whose_proof_is_not_read_leaves_both_heads_where_they_were() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    a_step_before_the_move_fails("store-head-proof", "produce-proof");
}

/// The run of both tests, with the fault at `place`.
fn a_step_before_the_move_fails(name: &str, place: &str) {
    let mut node = Node::new(name);
    node.start();
    let third = node.chain.finish_block().expect("block 3");
    assert_eq!(third.block_num(), 3);
    assert_eq!(node.stored_head(), 3);

    // The store has no room at the step.
    store_fault::arm(&format!("{place}!full"), 1);
    node.start();
    assert!(node.chain.finish_block().is_none(), "no block is produced");
    assert!(node.chain.get_block_context().is_none());
    assert_eq!(node.chain.get_head_state().block_num(), 3);
    assert_eq!(
        node.stored_head(),
        3,
        "the store's head is a block the fork database did not take"
    );
    assert_eq!(node.head_of_a_node_started_again(), 3);
    assert!(node.chain.store_failed().is_none());
    // The fork database goes on: block 4 again, on block 3. (The fault
    // tells no full-store watch; a node whose store is really full has
    // been told by the store itself, and stops.)
    node.start();
    {
        let bc = node.chain.get_block_context().unwrap().clone();
        let current = bc.current.borrow();
        assert_eq!(current.header.blockNum, 4);
        assert_eq!(current.header.previous, *third.block_id());
    }
    let fourth = node.chain.finish_block().expect("block 4");
    assert_eq!(fourth.block_num(), 4);
    assert_eq!(node.chain.get_head_state().block_num(), 4);
    assert_eq!(node.stored_head(), 4);
    assert_eq!(node.head_of_a_node_started_again(), 4);

    // The store fails, and not for lack of room: the node is to stop,
    // and what it starts again on is the block the fork database holds.
    store_fault::arm(place, 1);
    node.start();
    assert!(node.chain.finish_block().is_none(), "no block is produced");
    assert_eq!(node.chain.get_head_state().block_num(), 4);
    let (what, why) = node.chain.store_failed().expect("the store failed").clone();
    assert_eq!(what, "block 5: not produced");
    assert_eq!(why, format!("test fault: the store fails at {place}"));
    assert_eq!(
        node.stored_head(),
        4,
        "the store's head is a block the fork database did not take"
    );
    assert_eq!(node.head_of_a_node_started_again(), 4);
}
