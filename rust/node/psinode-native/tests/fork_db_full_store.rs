//! What the fork database does with a block that fails, when the store is
//! full and when it is not (gap 12; `psinode/SNAPSHOT-AND-BLOCKLOG.md`,
//! "Storage full"). The chain is not executed by services: the tests make
//! headers and a test executor stands in for a block's execution. Here the
//! executor really writes to the store (a mebibyte a block), on a store of
//! the test's own bounded at 256 MiB, so "the store refused a write" is the
//! engine's refusal and not a pretence.
//!
//! The path that was traced (the first full run of the live phase
//! `storage-full` executed one block 3,921 times):
//!
//! 1. a node that catches up takes in a run of blocks before it executes
//!    them, and a later header makes an earlier block irreversible
//!    (`set_subtree`, "made irreversible by a subsequent block"): fork
//!    choice is then confined to the descendants of that block, and the
//!    blocks between the head and it are no longer in `by_order_index`;
//! 2. one of those blocks fails. `blacklist_subtree` marked it invalid,
//!    found it was not in `by_order_index`, and returned: nothing was
//!    removed (the C++ loop from `byOrderIndex.find(root->order())` does
//!    the same, `ForkDb.hpp:1037`);
//! 3. `async_switch_fork`'s loop therefore chose the same best block again,
//!    whose path starts with the block that fails, and executed it again,
//!    without end and without returning to the node's loop.
//!
//! So the loop was `ForkDb::async_switch_fork`'s own, and it did not need a
//! full store: any block that fails below an irreversible block that is
//! not executed yet ran into it.

mod common;

use common::Scratch;
use psibase::{AccountNumber, Block, BlockHeader, Checksum256, DbId, SignedBlock};
use psinode_native::db::{Database, SharedDatabase};
use psinode_native::fork_db::{ForkDb, ForkError};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::Rc;

const GENESIS: Checksum256 = Checksum256([0u8; 32]);
const LIMIT: u64 = 256 << 20;

/// What the test tells the executor, and what the executor did.
#[derive(Default)]
struct Script {
    /// Blocks that are bad: the executor refuses them whatever the store
    /// says.
    invalid: BTreeSet<Checksum256>,
    /// Blocks whose execution writes until the store refuses.
    fills: BTreeSet<Checksum256>,
    /// How many times each block was executed.
    executed: BTreeMap<u32, u32>,
}

struct Chain {
    db: ForkDb,
    script: Rc<RefCell<Script>>,
    accepted: Rc<RefCell<Vec<u32>>>,
}

/// One "execution": a row of a mebibyte in a state of its own. The state
/// is not what the fork database keeps for the block (that is the state
/// before, as in `tests/fork_db.rs`); it is there to use the store.
fn write_a_mebibyte(shared: &SharedDatabase, key: u32) -> psinode_native::db::Result<()> {
    let writer = shared.create_writer();
    let database = Database::new(shared.clone(), shared.get_head());
    let session = database.start_write(writer.clone())?;
    database.kv_put_raw(DbId::Service, &key.to_be_bytes(), &vec![key as u8; 1 << 20])?;
    let mut id = [0xee; 32];
    id[..4].copy_from_slice(&key.to_be_bytes());
    let revision = session.write_revision(&id.into())?;
    shared.set_head(&writer, revision)
}

fn open(dir: &Path, max_bytes: u64, mode: OpenMode) -> Chain {
    let mut config = DatabaseConfig::with_sizes(1 << 26);
    config.max_bytes = max_bytes;
    config.min_free_bytes = 0;
    let shared = SharedDatabase::open(dir, &config, mode).unwrap();
    let system_context = Rc::new(SystemContext::new(
        shared.clone(),
        WasmCache::new(4, None).unwrap(),
    ));
    let script: Rc<RefCell<Script>> = Rc::default();
    let (script2, shared2) = (script.clone(), shared.clone());
    let mut db = ForkDb::new_for_test(
        system_context,
        Box::new(move |prev, block| {
            let header = &block.block.header;
            let id = psibase::block_id(header);
            let times = {
                let mut script = script2.borrow_mut();
                let times = script.executed.entry(header.blockNum).or_default();
                *times += 1;
                *times
            };
            // (What the fork database did before the fix: see the module.)
            assert!(
                times <= 20,
                "block {} was executed {times} times in one test",
                header.blockNum
            );
            if script2.borrow().fills.contains(&id) {
                // Writes until the store has no room: the error is the
                // engine's.
                for key in 0..4096u32 {
                    write_a_mebibyte(&shared2, 1_000_000 + key)?;
                }
                panic!("a store bounded at 256 MiB took 4 GiB");
            }
            if script2.borrow().invalid.contains(&id) {
                return Err(psinode_native::Error::msg(
                    "the test says this block is bad",
                ));
            }
            write_a_mebibyte(&shared2, header.blockNum)?;
            Ok(prev
                .revision
                .clone()
                .expect("the block before was executed"))
        }),
    )
    .unwrap();
    db.set_term(1);
    Chain {
        db,
        script,
        accepted: Rc::default(),
    }
}

/// Blocks 2 to `last` on genesis, the same every time.
fn blocks(last: u32) -> Vec<SignedBlock> {
    let mut out = Vec::new();
    let mut previous = GENESIS;
    for num in 2..=last {
        let header = BlockHeader {
            previous,
            blockNum: num,
            producer: AccountNumber::new(1),
            term: 1,
            // The states of these tests hold no row of the deployment tree.
            deploymentRoot: Some(psibase::deployments::empty()),
            ..Default::default()
        };
        previous = psibase::block_id(&header);
        out.push(SignedBlock {
            block: Block {
                header,
                ..Default::default()
            },
            signature: Vec::new(),
            auxConsensusData: None,
        });
    }
    out
}

fn id_of(block: &SignedBlock) -> Checksum256 {
    psibase::block_id(&block.block.header)
}

impl Chain {
    fn insert_all(&mut self, blocks: &[SignedBlock]) {
        for block in blocks {
            self.db.insert_block(block.clone()).unwrap();
        }
    }
    fn switch(&mut self) -> Result<Option<Checksum256>, ForkError> {
        let accepted = self.accepted.clone();
        self.db
            .async_switch_fork(&mut |_, state| {
                accepted.borrow_mut().push(state.block_num());
                Ok(())
            })
            .map(|head| head.map(|info| info.blockId))
    }
    fn head_num(&self) -> u32 {
        self.db.get_head_state().block_num()
    }
    fn executed(&self, num: u32) -> u32 {
        self.script
            .borrow()
            .executed
            .get(&num)
            .copied()
            .unwrap_or(0)
    }
    fn accepted(&self) -> Vec<u32> {
        self.accepted.borrow().clone()
    }
}

/// The traced path, without a full store: a bad block below a block that
/// later headers made irreversible. It is executed once; the chain that
/// was made irreversible cannot be followed, which is a consensus failure
/// (before: executed again without end).
#[test]
fn a_bad_block_below_an_irreversible_block_is_executed_once_and_ends_fork_choice() {
    let scratch = Scratch::new("bad-below-root");
    let mut c = open(scratch.path(), 0, OpenMode::CreateNew);
    let chain = blocks(10);
    c.insert_all(&chain);
    // Block 5 is bad; block 8 was made irreversible by a later header
    // while the head was still block 1.
    c.script.borrow_mut().invalid.insert(id_of(&chain[3]));
    c.db.set_subtree(&id_of(&chain[6]), "made irreversible by a subsequent block")
        .unwrap();
    assert_eq!(c.switch(), Err(ForkError::ConsensusFailure));
    assert_eq!(c.accepted(), [2, 3, 4]);
    assert_eq!(c.head_num(), 4);
    assert_eq!(c.executed(5), 1, "the bad block was executed once");
    for num in 6..=10 {
        assert_eq!(
            c.executed(num),
            0,
            "block {num} is on a bad block and is not executed"
        );
    }
    // It and everything on it is invalid, the irreversible block too.
    for block in &chain[3..] {
        let state = c.db.get_state(&id_of(block)).unwrap();
        assert!(
            state.invalid && state.revision.is_none(),
            "block {}",
            block.block.header.blockNum
        );
    }
    // Asked again, the answer is the same and nothing is executed again.
    assert_eq!(c.switch(), Err(ForkError::ConsensusFailure));
    assert_eq!(c.executed(5), 1);
    assert_eq!(c.head_num(), 4);
}

/// (b) A good block that the store had no room for: it is not accepted,
/// not marked invalid, nothing on it is executed, and the call returns to
/// the node with an error (the node is stopping). With room made (the
/// node started again with a higher limit) it is executed in full and
/// accepted, and so is everything on it.
#[test]
fn a_good_block_refused_for_space_is_accepted_after_space_is_made() {
    for root_ahead in [false, true] {
        let scratch = Scratch::new("good-refused");
        let chain = blocks(10);
        {
            let mut c = open(scratch.path(), LIMIT, OpenMode::CreateNew);
            c.insert_all(&chain);
            c.script.borrow_mut().fills.insert(id_of(&chain[3]));
            if root_ahead {
                c.db.set_subtree(&id_of(&chain[6]), "made irreversible by a subsequent block")
                    .unwrap();
            }
            let refused = c.switch().unwrap_err();
            let ForkError::Other(error) = &refused else {
                panic!("a full store is not a consensus failure (root ahead: {root_ahead})");
            };
            assert!(
                error
                    .to_string()
                    .contains("not executed, the store is full"),
                "{error}"
            );
            // The error is typed, and the fork database says which block
            // it was: what the node stops on.
            assert!(error.is_storage_full(), "{error:?}");
            assert_eq!(
                c.db.refused_for_space().map(|r| r.0),
                Some(id_of(&chain[3]))
            );
            assert!(c.db.last_rejected.is_none(), "not a rejected block");
            assert_eq!(c.accepted(), [2, 3, 4], "root ahead: {root_ahead}");
            assert_eq!(c.head_num(), 4);
            assert_eq!(c.executed(5), 1, "one attempt, root ahead: {root_ahead}");
            let state = c.db.get_state(&id_of(&chain[3])).unwrap();
            assert!(
                !state.invalid,
                "a block the store had no room for is not a bad block"
            );
            assert!(state.revision.is_none(), "and it is not executed");
            for block in &chain[4..] {
                let state = c.db.get_state(&id_of(block)).unwrap();
                assert!(!state.invalid && state.revision.is_none());
                assert_eq!(c.executed(block.block.header.blockNum), 0);
            }
            // Offered again while the store is still full (the node has
            // not stopped yet): tried again in full, refused again; never
            // taken for executed.
            assert!(matches!(c.switch(), Err(ForkError::Other(_))));
            assert_eq!(c.executed(5), 2);
            assert_eq!(c.head_num(), 4);
            assert!(c
                .db
                .get_state(&id_of(&chain[3]))
                .unwrap()
                .revision
                .is_none());
        }
        // Space is made: the same directory, a higher limit, the blocks
        // from the peers again.
        let mut c = open(scratch.path(), LIMIT * 4, OpenMode::Resize);
        c.insert_all(&chain);
        if root_ahead {
            c.db.set_subtree(&id_of(&chain[6]), "made irreversible by a subsequent block")
                .unwrap();
        }
        assert_eq!(c.switch(), Ok(Some(id_of(&chain[8]))));
        assert_eq!(c.accepted(), (2..=10).collect::<Vec<_>>());
        assert_eq!(c.head_num(), 10);
        for num in 2..=10 {
            assert_eq!(c.executed(num), 1, "block {num} was executed in full, once");
        }
        assert!(c
            .db
            .get_state(&id_of(&chain[3]))
            .unwrap()
            .revision
            .is_some());
    }
}

/// (a) A block that is bad AND whose execution found the store full. It
/// is never accepted: not then (it is not executed, and neither is
/// anything on it); not when it is offered again in the same run, with
/// the store still full, where it fails as the bad block it is and is
/// invalid (only a block's own refusal by the store spares it the mark,
/// not a full store as such); and not after space is made, where it is
/// executed again in full and is invalid with everything on it. It never
/// loops.
#[test]
fn a_bad_block_that_met_a_full_store_is_never_accepted() {
    for root_ahead in [false, true] {
        let scratch = Scratch::new("bad-and-full");
        let chain = blocks(10);
        let bad = id_of(&chain[3]);
        {
            let mut c = open(scratch.path(), LIMIT, OpenMode::CreateNew);
            c.insert_all(&chain);
            // Bad, and its execution fills the store before it gets as
            // far as finding that out.
            c.script.borrow_mut().invalid.insert(bad);
            c.script.borrow_mut().fills.insert(bad);
            if root_ahead {
                c.db.set_subtree(&id_of(&chain[6]), "made irreversible by a subsequent block")
                    .unwrap();
            }
            assert!(
                matches!(c.switch(), Err(ForkError::Other(_))),
                "root ahead: {root_ahead}"
            );
            assert_eq!(c.accepted(), [2, 3, 4]);
            assert_eq!(c.head_num(), 4);
            // Not known to be bad (the store refused before the block
            // could be judged), and not accepted either.
            let state = c.db.get_state(&bad).unwrap();
            assert!(!state.invalid && state.revision.is_none());
            // The store is full from here on, and the block is offered
            // again. This time its execution gets as far as finding the
            // block bad: that is the block's own failure, not the
            // store's, so it is invalid as a bad block always is, with
            // everything on it. A full store does not shelter it.
            c.script.borrow_mut().fills.clear();
            // (the store is still full: another write is refused)
            assert!(
                write_a_mebibyte(&c.db.system_context().shared_database, 2_000_000)
                    .is_err_and(|e| psinode_native::Error::from(e).is_storage_full())
            );
            if root_ahead {
                assert_eq!(c.switch(), Err(ForkError::ConsensusFailure));
            } else {
                assert_eq!(c.switch(), Ok(None));
            }
            assert_eq!(
                c.executed(5),
                2,
                "executed again in full, not taken for known"
            );
            assert_eq!(c.head_num(), 4);
            assert_eq!(c.accepted(), [2, 3, 4]);
            for block in &chain[3..] {
                let state = c.db.get_state(&id_of(block)).unwrap();
                assert!(state.invalid && state.revision.is_none());
            }
            // and it is not tried again
            let _ = c.switch();
            assert_eq!(c.executed(5), 2);
            for num in 6..=10 {
                assert_eq!(c.executed(num), 0);
            }
        }
        // Space is made. The block is executed again in full and is the
        // bad block it always was.
        let mut c = open(scratch.path(), LIMIT * 4, OpenMode::Resize);
        c.insert_all(&chain);
        c.script.borrow_mut().invalid.insert(bad);
        if root_ahead {
            c.db.set_subtree(&id_of(&chain[6]), "made irreversible by a subsequent block")
                .unwrap();
            // (the chain that was made irreversible holds a bad block)
            assert_eq!(c.switch(), Err(ForkError::ConsensusFailure));
        } else {
            assert_eq!(c.switch(), Ok(Some(id_of(&chain[2]))));
        }
        assert_eq!(c.accepted(), [2, 3, 4]);
        assert_eq!(c.head_num(), 4);
        assert_eq!(c.executed(5), 1, "executed in full after the restart");
        for block in &chain[3..] {
            let state = c.db.get_state(&id_of(block)).unwrap();
            assert!(
                state.invalid && state.revision.is_none(),
                "block {}",
                block.block.header.blockNum
            );
        }
        for num in 6..=10 {
            assert_eq!(c.executed(num), 0, "block {num} is never executed");
        }
        assert!(c
            .db
            .last_rejected
            .as_ref()
            .is_some_and(|r| r.0 == bad && r.1.contains("this block is bad")));
    }
}
