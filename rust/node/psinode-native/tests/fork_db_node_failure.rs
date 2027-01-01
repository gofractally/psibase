//! A node's own failure while it executes a received block is not a
//! verdict on the block (gofractally/psibase#2500; INDEX-THREADS.md, "A
//! node's own failure: the closed list", and what the fork database does
//! with each kind).
//!
//! The executor here is a script (`ForkDb::new_for_test`): it fails a
//! block with the error the test names, typed as the node's execution
//! gives it. That an index thread's failure reaches the fork database
//! with its type is `tests/index_threads.rs`,
//! `a_threads_failure_keeps_its_kind_through_the_join`.

mod common;

use common::Scratch;
use psibase::{AccountNumber, Block, BlockHeader, Checksum256, SignedBlock};
use psinode_native::db::SharedDatabase;
use psinode_native::fork_db::{ForkDb, ForkError};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_native::Error;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

const GENESIS: Checksum256 = Checksum256([0u8; 32]);

#[derive(Default)]
struct Script {
    /// Blocks whose execution fails, and with what.
    fails: BTreeMap<Checksum256, Error>,
    /// How many times each block was executed.
    executed: BTreeMap<u32, u32>,
}

struct Chain {
    db: ForkDb,
    script: Rc<RefCell<Script>>,
    accepted: Rc<RefCell<Vec<u32>>>,
    _scratch: Scratch,
}

fn open(name: &str) -> Chain {
    let scratch = Scratch::new(name);
    let shared = SharedDatabase::open(
        scratch.path(),
        &DatabaseConfig::with_sizes(1 << 26),
        OpenMode::CreateNew,
    )
    .unwrap();
    let system_context = Rc::new(SystemContext::new(shared, WasmCache::new(4, None).unwrap()));
    let script: Rc<RefCell<Script>> = Rc::default();
    let script2 = script.clone();
    let mut db = ForkDb::new_for_test(
        system_context,
        Box::new(move |prev, block| {
            let header = &block.block.header;
            let mut script = script2.borrow_mut();
            let times = script.executed.entry(header.blockNum).or_default();
            *times += 1;
            assert!(
                *times <= 50,
                "block {} was executed {times} times in one test",
                header.blockNum
            );
            if let Some(error) = script.fails.get(&psibase::block_id(header)) {
                return Err(error.clone());
            }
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
        _scratch: scratch,
    }
}

/// Blocks 2 to `last` on genesis.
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
    /// Block 5 and what builds on it: not invalid, not executed.
    fn assert_untouched(&self, chain: &[SignedBlock]) {
        assert!(
            self.db.last_rejected.is_none(),
            "not a rejected block: {:?}",
            self.db.last_rejected
        );
        for block in &chain[3..] {
            let state = self.db.get_state(&id_of(block)).unwrap();
            assert!(
                !state.invalid,
                "block {} is not a bad block",
                block.block.header.blockNum
            );
            assert!(state.revision.is_none());
        }
        assert_eq!(self.head_num(), 4);
    }
}

fn kinds() -> Vec<(&'static str, Error)> {
    vec![
        (
            "storage",
            Error::Storage("data file: input/output error".into()),
        ),
        ("engine", Error::Engine("no free instance slot".into())),
        (
            "thread",
            Error::Engine("index thread 2 could not run: no context".into()),
        ),
        ("timeout", Error::Timeout),
        ("deferred", Error::Deferred("put off".into())),
    ]
}

/// A valid block whose execution fails for a cause that is the node's is
/// not marked invalid, and is executed and accepted when the cause is
/// gone.
#[test]
fn a_block_the_node_could_not_execute_is_not_invalid_and_is_taken_later() {
    for (name, error) in kinds() {
        let _clock = psinode_native::clock::mock::install(Duration::from_secs(1_700_000_000), 1);
        let chain = blocks(10);
        let mut c = open(&format!("node-failure-{name}"));
        c.insert_all(&chain);
        c.script
            .borrow_mut()
            .fails
            .insert(id_of(&chain[3]), error.clone());
        let _ = c.switch();
        c.assert_untouched(&chain);
        assert_eq!(c.executed(5), 1, "{name}");
        // The cause is gone
        c.script.borrow_mut().fails.clear();
        psinode_native::clock::mock::advance(Duration::from_secs(61));
        assert_eq!(c.switch().ok().flatten(), Some(id_of(&chain[8])), "{name}");
        assert_eq!(c.head_num(), 10);
        assert_eq!(c.executed(5), 2, "{name}");
        assert_eq!(*c.accepted.borrow(), (2..=10).collect::<Vec<_>>(), "{name}");
    }
}

/// The store failed under the block (not for lack of room): the call ends
/// with the typed error and the fork database names the block, which is
/// what the node stops on. Nothing is left to be tried again.
#[test]
fn a_store_that_fails_under_a_block_ends_the_call_with_the_typed_error() {
    let chain = blocks(10);
    let mut c = open("node-failure-store");
    c.insert_all(&chain);
    c.script.borrow_mut().fails.insert(
        id_of(&chain[3]),
        Error::Storage("data file: input/output error".into()),
    );
    let Err(ForkError::Other(error)) = c.switch() else {
        panic!("a store that failed is neither a head nor a consensus failure")
    };
    assert!(matches!(error, Error::Storage(_)), "{error:?}");
    assert!(
        error
            .to_string()
            .contains("not executed, the store failed: data file: input/output error"),
        "{error}"
    );
    let (what, why) =
        c.db.store_failed()
            .cloned()
            .expect("what the store failed under");
    assert!(
        what.starts_with("block 5 ") && what.ends_with(": not executed"),
        "{what}"
    );
    assert_eq!(why, "data file: input/output error");
    assert!(c.db.untaken().is_none() && c.db.refused_for_space().is_none());
    c.assert_untouched(&chain);
    assert_eq!(*c.accepted.borrow(), [2, 3, 4]);
}

/// The other kinds: the call ends well with the head on the block before,
/// and the block is tried again when a block that builds on it has
/// arrived (a second after the last attempt at the soonest) and at
/// lengthening intervals of 60 s at most; never twice in one call, and
/// never by a call that comes sooner.
#[test]
fn a_block_left_untaken_is_tried_again_on_a_schedule() {
    use psinode_native::clock::mock::advance;
    use psinode_native::fork_db::Untaken;
    for (name, error) in kinds().into_iter().skip(1) {
        let _clock = psinode_native::clock::mock::install(Duration::from_secs(1_700_000_000), 1);
        let chain = blocks(12);
        let (five, more) = (id_of(&chain[3]), &chain[9..]);
        let mut c = open(&format!("untaken-{name}"));
        c.insert_all(&chain[..9]);
        c.script.borrow_mut().fails.insert(five, error.clone());
        let began = psinode_native::clock::system_now();
        assert_eq!(
            c.switch(),
            Ok(Some(id_of(&chain[2]))),
            "{name}: the head is the block before"
        );
        c.assert_untouched(&chain[..9]);
        assert!(c.db.store_failed().is_none());
        let untaken = c.db.untaken().cloned().expect("the block is named");
        assert_eq!(
            (
                untaken.id,
                untaken.block_num,
                untaken.attempts,
                untaken.logged
            ),
            (five, 5, 1, 1),
            "{name}"
        );
        assert_eq!(
            (untaken.error.as_str(), untaken.since),
            (error.to_string().as_str(), began),
            "{name}"
        );
        let at = |c: &Chain| {
            c.db.untaken_retry_at()
                .expect("a time")
                .duration_since(psinode_native::clock::now())
        };
        assert_eq!(at(&c), Untaken::FIRST_WAIT);
        // Called again at once, and again: nothing is executed
        for _ in 0..3 {
            assert_eq!(c.switch(), Ok(None), "{name}");
        }
        assert_eq!(
            c.executed(5),
            1,
            "{name}: no second attempt in the same moment"
        );
        // A second later: the second attempt; the next is 2 s away
        advance(Duration::from_secs(1));
        assert_eq!(c.switch(), Ok(None));
        assert_eq!(
            (
                c.executed(5),
                c.db.untaken().unwrap().attempts,
                c.db.untaken().unwrap().logged
            ),
            (2, 2, 2),
            "{name}"
        );
        assert_eq!(at(&c), Duration::from_secs(2));
        // A block that builds on it arrives: tried again if a second has
        // passed since the last attempt, not before
        advance(Duration::from_millis(500));
        c.insert_all(&more[..1]);
        assert_eq!(c.switch(), Ok(None));
        assert_eq!(c.executed(5), 2, "{name}: half a second after an attempt");
        advance(Duration::from_millis(600));
        assert_eq!(c.switch(), Ok(None));
        assert_eq!(
            (
                c.executed(5),
                c.db.untaken().unwrap().attempts,
                c.db.untaken().unwrap().logged
            ),
            (3, 3, 2),
            "{name}"
        );
        // and the same path again is not a reason
        assert_eq!(c.switch(), Ok(None));
        c.insert_all(&more[1..2]);
        assert_eq!(c.switch(), Ok(None));
        assert_eq!(c.executed(5), 3, "{name}");
        // The timer is where it was (0.9 s away), and from there the
        // waits double up to a minute
        assert_eq!(at(&c), Duration::from_millis(900));
        let mut waits = Vec::new();
        for _ in 0..9 {
            let wait = at(&c);
            advance(wait);
            assert_eq!(c.switch(), Ok(None));
            c.db.untaken_retry_done();
            waits.push(at(&c).as_secs());
        }
        assert_eq!(waits, [4, 8, 16, 32, 60, 60, 60, 60, 60], "{name}");
        assert_eq!(c.executed(5), 12, "{name}");
        c.assert_untouched(&chain);
        // A call for the timer that made no attempt asks for the next
        // one a wait away, not at once
        advance(Duration::from_secs(60));
        c.db.untaken_retry_done();
        assert_eq!(at(&c), Duration::from_secs(60));
        // The cause is gone: at the next attempt the block and what
        // builds on it are executed, and nothing is left of the failure
        c.script.borrow_mut().fails.clear();
        advance(Duration::from_secs(60));
        assert_eq!(c.switch(), Ok(Some(id_of(&chain[10]))), "{name}");
        assert_eq!(c.head_num(), 12);
        assert!(c.db.untaken().is_none() && c.db.untaken_retry_at().is_none());
        assert_eq!(*c.accepted.borrow(), (2..=12).collect::<Vec<_>>(), "{name}");
    }
}

/// A block that fails as a block is invalid as always, with what builds on
/// it.
#[test]
fn a_block_that_fails_as_a_block_is_invalid() {
    let chain = blocks(10);
    let mut c = open("block-failure");
    c.insert_all(&chain);
    c.script.borrow_mut().fails.insert(
        id_of(&chain[3]),
        Error::msg("the test says this block is bad"),
    );
    assert_eq!(c.switch(), Ok(Some(id_of(&chain[2]))));
    assert_eq!(
        c.db.last_rejected.as_ref().map(|rejected| rejected.0),
        Some(id_of(&chain[3]))
    );
    assert!(c
        .db
        .get_state(&id_of(&chain[3]))
        .is_none_or(|state| state.invalid));
    assert!(c.db.untaken().is_none() && c.db.store_failed().is_none());
    assert_eq!(c.executed(5), 1);
}

/// A block left untaken is reported while the node waits for it: when the
/// head has passed its height on another branch, it is not reported any
/// more and no retry is asked for, though the fork database still holds
/// the block.
#[test]
fn a_block_left_untaken_is_not_reported_when_the_head_passed_it_on_another_branch() {
    let _clock = psinode_native::clock::mock::install(Duration::from_secs(1_700_000_000), 1);
    let chain = blocks(6);
    let mut c = open("node-failure-other-branch");
    c.insert_all(&chain);
    c.script.borrow_mut().fails.insert(
        id_of(&chain[3]),
        Error::Engine("no free instance slot".into()),
    );
    let _ = c.switch();
    assert_eq!(c.head_num(), 4);
    assert_eq!(c.db.untaken().map(|untaken| untaken.block_num), Some(5));
    // Another branch from block 4, in a later term: blocks 5 to 8.
    let mut other = Vec::new();
    let mut previous = id_of(&chain[2]);
    for num in 5..=8 {
        let header = BlockHeader {
            previous,
            blockNum: num,
            producer: AccountNumber::new(1),
            term: 2,
            deploymentRoot: Some(psibase::deployments::empty()),
            ..Default::default()
        };
        previous = psibase::block_id(&header);
        other.push(SignedBlock {
            block: Block {
                header,
                ..Default::default()
            },
            signature: Vec::new(),
            auxConsensusData: None,
        });
    }
    c.db.set_term(2);
    c.insert_all(&other);
    // (the first block of the other branch alone: the head is at the
    // untaken block's height, on the other branch)
    c.switch().unwrap();
    assert_eq!(c.db.get_head_state().block_id(), &id_of(&other[3]));
    assert_eq!(
        c.executed(5),
        2,
        "block 5 of the first branch once, that of the other once"
    );
    let state =
        c.db.get_state(&id_of(&chain[3]))
            .expect("the block is still held");
    assert!(!state.invalid && state.revision.is_none());
    assert!(c.db.untaken().is_none(), "{:?}", c.db.untaken());
    assert!(c.db.untaken_retry_at().is_none());
    assert!(c.db.last_rejected.is_none());
}
