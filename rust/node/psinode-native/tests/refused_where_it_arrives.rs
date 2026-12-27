//! A block that breaks a rule of its header is refused by the node it is
//! sent to, on real fork databases and real block contexts: where the
//! block arrives (`ForkDb::insert_block`, then the choice of a head) and
//! where a block is executed (`fork_db::execute_block`).
//!
//! Here: a block whose header carries a deployment root that is there but
//! is not the root of the tree the block's own writes leave
//! (doc/consensus/deployment-directory.md; doc/consensus/header-v2.md,
//! rules 5 and 6). A header WITHOUT the root is
//! `tests/deployment_root.rs`, `a_block_whose_header_has_no_root_is_not_taken`.
//!
//! The chain is the one of `tests/deployment_root.rs`, cut down to what
//! these cases need: a first block whose one service is a `transact` with
//! the privilege that puts the row of the `native` database a transaction
//! names. The put of a code row goes through the node's write checks and
//! is in a transaction of its block, so a second node that is sent the
//! block makes the same write and ends the block with the same tree.
//! The producer has no key: the empty signature is its signature of any
//! block, so a block whose header a test changed is signed as it stands.

mod common;
use common::Scratch;
use psibase::{
    AccountNumber, Action, BlockTime, Checksum256, CodeRow, GenesisActionData, GenesisService,
    SignedBlock, SignedTransaction, Tapos, Transaction,
};
use psinode_native::db::SharedDatabase;
use psinode_native::fork_db::{execute_block, ForkDb, ForkError};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::rc::Rc;

// ── The chain ───────────────────────────────────────────────────────────────

/// A `transact` that makes the one put a transaction carries after the
/// marker `PUT!`, on the `native` database: `klen key vlen(2) value`. A
/// transaction without the marker (the first block's, `startBlock`) does
/// nothing.
const TRANSACT: &str = r#"
(module
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32) (result i64)))
  (memory (export "memory") 2)
  ;; (the transaction is placed at 1024 for processTransaction)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32))
  (func (export "processTransaction") (param $at i32) (param $size i32)
    (local $p i32) (local $end i32) (local $klen i32) (local $v i32)
    (local.set $end (i32.add (i32.const 1024) (local.get $size)))
    (local.set $p (i32.const 1024))
    (block $found
      (loop $scan
        (if (i32.ge_u (i32.add (local.get $p) (i32.const 4)) (local.get $end)) (then (return)))
        (br_if $found (i32.eq (i32.load align=1 (local.get $p)) (i32.const 0x21545550)))
        (local.set $p (i32.add (local.get $p) (i32.const 1)))
        (br $scan)))
    (local.set $klen (i32.load8_u (i32.add (local.get $p) (i32.const 4))))
    (local.set $p (i32.add (local.get $p) (i32.const 5)))
    (local.set $v (i32.add (local.get $p) (local.get $klen)))
    ;; (the native database, no prefix, to read and to write)
    (drop (call $kvPut
      (call $kvOpen (i32.const 2) (i32.const 0) (i32.const 0) (i32.const 3))
      (local.get $p) (local.get $klen)
      (i32.add (local.get $v) (i32.const 2)) (i32.load16_u align=1 (local.get $v))
      (i32.const 0)))))
"#;

fn signed(transaction: Transaction) -> SignedTransaction {
    SignedTransaction {
        transaction: psio::pssz::Nested::new(&transaction).unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    }
}

/// The first block's transaction: `transact` and no other service.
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

/// A transaction that puts the code row of `account`, which gives the
/// account a leaf in the deployment tree.
fn puts_a_code_row(account: &str) -> SignedTransaction {
    let row = CodeRow {
        codeNum: AccountNumber::from_exact(account).unwrap(),
        flags: 0,
        codeHash: [0x11; 32],
        vmType: 0,
        vmVersion: 1,
    };
    let (key, value) = (psio::to_key(&row.key()), psio::to_pssz(&row));
    let mut data = b"PUT!".to_vec();
    data.push(key.len() as u8);
    data.extend_from_slice(&key);
    data.extend_from_slice(&(value.len() as u16).to_le_bytes());
    data.extend_from_slice(&value);
    signed(Transaction {
        tapos: Tapos {
            expiration: psibase::TimePointSec::from_ticks(1),
            ..Default::default()
        },
        actions: vec![Action {
            rawData: data,
            ..Default::default()
        }],
        claims: Vec::new(),
    })
}

/// A node: a store and a fork database.
struct Node {
    system_context: Rc<SystemContext>,
    db: ForkDb,
    /// The last field: the folder is removed when the database in it has
    /// been closed.
    _scratch: Scratch,
}

impl Node {
    fn new(name: &str) -> Node {
        let scratch = Scratch::new(name);
        let shared = SharedDatabase::open(
            &scratch.join("node"),
            &DatabaseConfig::with_sizes(1 << 27),
            OpenMode::CreateNew,
        )
        .unwrap();
        let system_context = Rc::new(SystemContext::new(
            shared,
            WasmCache::new(16, None).unwrap(),
        ));
        let mut db = ForkDb::new(system_context.clone()).unwrap();
        db.set_term(1);
        Node {
            system_context,
            db,
            _scratch: scratch,
        }
    }

    fn head(&self) -> Checksum256 {
        *self.db.get_head_state().block_id()
    }

    /// Produces the next block with these transactions (the first block
    /// with its own before them).
    fn produce(&mut self, transactions: Vec<SignedTransaction>) -> SignedBlock {
        let head = self.db.get_head_state().block_num();
        let producer: AccountNumber = "prod".parse().unwrap();
        let time = BlockTime::from_ticks(1_800_000_000 + head);
        self.db
            .start_block(time, producer, 1, if head < 2 { 0 } else { head })
            .unwrap();
        if head < 2 {
            let bc = self.db.get_block_context().unwrap().clone();
            let (trace, result) = bc.push_transaction(genesis(), true, true);
            result.unwrap_or_else(|e| panic!("the first block: {e}\n{trace}"));
        }
        for transaction in transactions {
            self.db.push_transaction(transaction).unwrap();
        }
        let state = self.db.finish_block().expect("a block");
        assert_eq!(self.db.store_failed(), None);
        let stored = self.db.get(state.block_id()).unwrap().expect("the block");
        (*stored.block).clone()
    }

    /// Takes a block from another node. What the fork database made of
    /// it: the id of the new head, if the head moved.
    fn receive(&mut self, block: &SignedBlock) -> Result<Option<Checksum256>, ForkError> {
        self.db
            .insert_block(block.clone())
            .map_err(ForkError::Other)?;
        self.db
            .async_switch_fork(&mut |_, _| Ok(()))
            .map(|head| head.map(|info| info.blockId))
    }
}

fn id_of(block: &SignedBlock) -> Checksum256 {
    psibase::block_id(&block.block.header)
}

/// The first two blocks of a chain, from the node that made them: the
/// first, whose one service gives the tree its first leaf, and one more,
/// in which a second account gets a code row and so the tree a second
/// leaf. The root of the second is not the root of the first.
fn two_blocks(name: &str) -> (SignedBlock, SignedBlock) {
    let mut producer = Node::new(name);
    let first = producer.produce(Vec::new());
    let later = producer.produce(vec![puts_a_code_row("alice")]);
    assert_eq!(producer.head(), id_of(&later));
    assert_eq!(
        later.block.transactions.len(),
        2,
        "the put is in the block, after the node's own transaction"
    );
    let (before, after) = (
        first.block.header.deploymentRoot.expect("a root"),
        later.block.header.deploymentRoot.expect("a root"),
    );
    assert_ne!(before, after, "the put moved the root");
    (first, later)
}

// ── A deployment root that is there and is not the tree's ───────────────────

/// What a node says of a block whose header is not the header its own
/// execution of the block ends with. The root is never copied from the
/// header that came (`BlockContext::write_revision` computes it from the
/// tree), so a root that is not the tree's gives the block another id
/// than the one it arrived under.
const NOT_THE_BLOCKS_ID: &str = "blockId does not match";

/// A BLOCK WHOSE HEADER CARRIES A DEPLOYMENT ROOT THAT IS NOT THE ROOT OF
/// THE TREE ITS WRITES LEAVE IS NOT TAKEN. The header has the member, so
/// the rule that every header has a root lets it through; and the block
/// is otherwise as its producer made it, with a signature that holds for
/// the header as it stands. Three wrong roots: the right one with its
/// first byte changed, with its last byte changed, and the root of the
/// block before (what a producer that did not look at the block's writes
/// would send). For the first block of a chain and for a later one.
///
/// WHERE IT ARRIVES the block is known and has a header state, as any
/// block whose header reads; the node executes it, ends it with the root
/// of its own tree, finds another id than the block's, and rejects it in
/// those words: the head stays where it was, the block never has an
/// executed state, and sent again it is skipped. WHERE IT IS EXECUTED
/// (`fork_db::execute_block`, whoever hands it the block) the failure is
/// the same words. And the block as it was made is taken afterwards.
///
/// Why it matters: the root is what a light client holds a proof of an
/// account's code against. A node that took the header's word for it
/// would sign and pass on a root that no state has.
#[test]
fn a_block_whose_header_has_a_root_that_is_not_the_trees_is_not_taken() {
    let (first, later) = two_blocks("wrong-root-producer");
    let root_of = |block: &SignedBlock| block.block.header.deploymentRoot.expect("a root");
    let with_root = |block: &SignedBlock, root: Checksum256| {
        let mut block = block.clone();
        block.block.header.deploymentRoot = Some(root);
        block
    };
    let byte_changed = |block: &SignedBlock, at: usize| {
        let mut root = root_of(block);
        root[at] ^= 1;
        with_root(block, root)
    };
    let wrong_first = [
        ("its first byte changed", byte_changed(&first, 0)),
        ("its last byte changed", byte_changed(&first, 31)),
    ];
    let wrong_later = [
        ("its first byte changed", byte_changed(&later, 0)),
        ("its last byte changed", byte_changed(&later, 31)),
        (
            "the root of the block before",
            with_root(&later, root_of(&first)),
        ),
    ];

    let refused = |node: &mut Node, block: &SignedBlock, what: &str| {
        let (id, head) = (id_of(block), node.head());
        assert_eq!(node.receive(block), Ok(None), "{what}: the head moved");
        assert_eq!(
            node.db.last_rejected,
            Some((id, NOT_THE_BLOCKS_ID.to_string())),
            "{what}"
        );
        for sent_again in [false, true] {
            if sent_again {
                assert_eq!(node.receive(block), Ok(None), "{what}, sent again");
            }
            assert_eq!(node.head(), head, "{what}");
            assert!(
                node.db.get(&id).unwrap().is_some(),
                "{what}: the block is known"
            );
            assert!(
                node.db
                    .get_state(&id)
                    .is_some_and(|state| state.revision.is_none()),
                "{what}: the block has a header state and was never executed to a state"
            );
        }
    };
    // Where a block is executed: on the state of the node's head.
    let executes = |node: &Node, block: &SignedBlock, what: &str| {
        let head = node.head();
        let failure = execute_block(
            &node.system_context,
            node.db.writer(),
            &node.db.get_head_state().clone(),
            block,
        )
        .err()
        .unwrap_or_else(|| panic!("{what}: the block was executed to a state"));
        assert_eq!(failure.error.to_string(), NOT_THE_BLOCKS_ID, "{what}");
        assert_eq!(node.head(), head, "{what}");
    };

    // A node that is sent the blocks.
    let mut follower = Node::new("wrong-root-follower");
    for (how, block) in &wrong_first {
        assert_ne!(id_of(block), id_of(&first));
        refused(&mut follower, block, &format!("the first block, {how}"));
    }
    assert_eq!(follower.receive(&first), Ok(Some(id_of(&first))));
    for (how, block) in &wrong_later {
        assert_ne!(id_of(block), id_of(&later));
        refused(&mut follower, block, &format!("a later block, {how}"));
    }
    assert_eq!(follower.receive(&later), Ok(Some(id_of(&later))));
    assert_eq!(
        follower.db.get_head_state().info.header.deploymentRoot,
        Some(root_of(&later)),
        "the head has the root its producer gave it"
    );

    // Nodes that are handed the blocks to execute, each on a state that
    // nothing else was executed on.
    for (how, block) in &wrong_first {
        let node = Node::new("wrong-root-executes-first");
        executes(&node, block, &format!("the first block, {how}, executed"));
    }
    for (how, block) in &wrong_later {
        let mut node = Node::new("wrong-root-executes-later");
        assert_eq!(node.receive(&first), Ok(Some(id_of(&first))));
        executes(&node, block, &format!("a later block, {how}, executed"));
    }
}
