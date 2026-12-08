//! Fork choice, commit and pruning of `ForkDb` (plan T14), on a chain whose
//! blocks are not executed by services: the tests make headers, and a test
//! executor says which blocks "execute". The rules tested are the C++ ones
//! (`ForkDb.hpp`; plan 2.9):
//!
//! * blocks are ordered by `(term, blockNum, blockId)`; the head is the
//!   greatest block with `term <= currentTerm` among the descendants of the
//!   current subtree root that are not invalid;
//! * a block that fails execution is invalid with all its descendants, and
//!   the head is the best of what is left;
//! * `commit` never passes the head and never goes back; committing confines
//!   fork choice to the descendants of the committed block;
//! * `gc` removes what is before the irreversible block and what forked from
//!   it.
//!
//! How a real chain behaves (signatures, execution, a store reopened) is in
//! `../../psinode/tests/replay_capture.rs`, against captures of C++ nodes.

mod common;

use common::Scratch;
use psibase::{AccountNumber, Block, BlockHeader, Checksum256, SignedBlock};
use psinode_native::db::SharedDatabase;
use psinode_native::fork_db::{ForkDb, ForkError, Xid};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

struct Chain {
    _scratch: Scratch,
    db: ForkDb,
    /// Blocks the test executor refuses.
    failing: Rc<RefCell<BTreeSet<Checksum256>>>,
    accepted: Rc<RefCell<Vec<u32>>>,
}

fn chain(name: &str) -> Chain {
    let scratch = Scratch::new(name);
    let config = DatabaseConfig::with_sizes(1 << 26);
    let shared = SharedDatabase::open(scratch.path(), &config, OpenMode::CreateNew).unwrap();
    let system_context = Rc::new(SystemContext::new(
        shared.clone(),
        WasmCache::new(4, None).unwrap(),
    ));
    let failing: Rc<RefCell<BTreeSet<Checksum256>>> = Rc::default();
    let failing2 = failing.clone();
    let db = ForkDb::new_for_test(
        system_context,
        Box::new(move |prev, block| {
            let id = psibase::block_id(&block.block.header);
            if failing2.borrow().contains(&id) {
                Err(psinode_native::Error::msg("the test says this block fails"))
            } else {
                Ok(prev.revision.clone().expect("the block before was executed"))
            }
        }),
    )
    .unwrap();
    let mut db = db;
    // A new chain is in term 0 (the term of the state before genesis) and
    // only blocks of terms up to the current one are eligible. Consensus
    // raises the term (`cft::update_term`, `bft::set_view`); the tests'
    // blocks are of term 1 unless they say otherwise.
    assert_eq!(db.current_term(), 0);
    db.set_term(1);
    Chain {
        _scratch: scratch,
        db,
        failing,
        accepted: Rc::default(),
    }
}

/// A block on `previous`; `salt` tells siblings apart.
fn block(previous: &Checksum256, num: u32, term: u32, commit: u32, salt: u64) -> SignedBlock {
    let header = BlockHeader {
        previous: *previous,
        blockNum: num,
        producer: AccountNumber::new(salt),
        term,
        commitNum: commit,
        ..Default::default()
    };
    SignedBlock {
        block: Block {
            header,
            ..Default::default()
        },
        signature: Vec::new(),
        auxConsensusData: None,
    }
}

fn id_of(block: &SignedBlock) -> Checksum256 {
    psibase::block_id(&block.block.header)
}

impl Chain {
    fn insert(&mut self, block: &SignedBlock) -> (Option<Checksum256>, bool) {
        self.db.insert_block(block.clone()).unwrap()
    }
    /// Inserts a run of blocks on `previous`: numbers `from..from + count`.
    fn extend(&mut self, previous: Checksum256, from: u32, count: u32, term: u32, salt: u64) -> Vec<Checksum256> {
        let mut ids = Vec::new();
        let mut prev = previous;
        for num in from..from + count {
            let b = block(&prev, num, term, 0, salt);
            prev = id_of(&b);
            assert_eq!(self.insert(&b), (Some(prev), true));
            ids.push(prev);
        }
        ids
    }
    fn switch(&mut self) -> Option<Checksum256> {
        let accepted = self.accepted.clone();
        self.db
            .async_switch_fork(&mut |_, state| {
                accepted.borrow_mut().push(state.block_num());
                Ok(())
            })
            .unwrap()
            .map(|info| info.blockId)
    }
    fn head(&self) -> Checksum256 {
        *self.db.get_head_state().block_id()
    }
}

const GENESIS: Checksum256 = [0u8; 32];

#[test]
fn a_new_chain() {
    let c = chain("new");
    assert_eq!(c.head(), GENESIS);
    assert_eq!(c.db.get_head().blockNum, 1);
    assert_eq!(c.db.commit_index(), 1);
    assert_eq!(c.db.get_block_id(1).unwrap(), GENESIS);
    assert!(c.db.in_best_chain(&Xid { id: GENESIS, num: 1 }));
    // An empty chain's producers: nobody.
    let (producers, next) = c.db.get_producers();
    assert_eq!(producers.size(), 0);
    assert!(next.is_none());
}

#[test]
fn insert_rules() {
    let mut c = chain("insert");
    let b2 = block(&GENESIS, 2, 1, 0, 1);
    assert_eq!(c.insert(&b2), (Some(id_of(&b2)), true));
    // Already known: its state, not inserted.
    assert_eq!(c.insert(&b2), (Some(id_of(&b2)), false));
    // The parent is missing: dropped.
    let orphan = block(&[9u8; 32], 5, 1, 0, 1);
    assert_eq!(c.insert(&orphan), (None, false));
    assert!(c.db.get_state(&id_of(&orphan)).is_none());
    assert!(c.db.get(&id_of(&orphan)).unwrap().is_none());
    // At or before the commit index: ignored.
    let b1 = block(&GENESIS, 1, 1, 0, 7);
    assert_eq!(c.insert(&b1), (None, false));
    // Nothing is the head until a fork switch.
    assert_eq!(c.head(), GENESIS);
    assert_eq!(c.switch(), Some(id_of(&b2)));
    assert_eq!(c.switch(), None);
    // erase: only what was just inserted.
    let b3 = block(&id_of(&b2), 3, 1, 0, 1);
    c.insert(&b3);
    c.db.erase(&id_of(&b3));
    assert!(c.db.get_state(&id_of(&b3)).is_none());
    assert_eq!(c.switch(), None);
    assert_eq!(c.head(), id_of(&b2));
}

#[test]
fn the_head_is_the_greatest_block_by_term_then_number_then_id() {
    let mut c = chain("order");
    // Two forks of term 1: the longer one wins.
    let a = c.extend(GENESIS, 2, 2, 1, 1); // 2, 3
    assert_eq!(c.switch(), Some(a[1]));
    let b = c.extend(GENESIS, 2, 3, 1, 2); // 2', 3', 4'
    assert_eq!(c.switch(), Some(b[2]));
    assert!(c.db.in_best_chain(&Xid { id: b[0], num: 2 }));
    assert!(!c.db.in_best_chain(&Xid { id: a[0], num: 2 }));
    // The same length: the greater id wins, and the head stays if it is it.
    let a4 = block(&a[1], 4, 1, 0, 1);
    c.insert(&a4);
    let expected = b[2].max(id_of(&a4));
    c.switch();
    assert_eq!(c.head(), expected);
    // A block of a later term is not eligible until the term is current...
    c.db.set_term(1);
    let t2 = block(&GENESIS, 2, 2, 0, 3);
    c.insert(&t2);
    c.switch();
    assert_eq!(c.head(), expected);
    // ...and then it wins over any block of an earlier term, however long
    // the earlier fork is.
    c.db.set_term(2);
    assert_eq!(c.switch(), Some(id_of(&t2)));
    assert_eq!(c.db.get_head().blockNum, 2);
    assert_eq!(c.db.get_block_id(3).unwrap(), GENESIS, "nothing at 3 on the new best chain");
    // No block was executed twice: at most one execution per block made.
    let accepted = c.accepted.borrow().clone();
    assert!(accepted.len() <= 7 && accepted.len() >= 6, "{accepted:?}");
    assert_eq!(accepted.iter().filter(|n| **n == 2).count(), 3);
}

#[test]
fn a_block_that_fails_takes_its_descendants_with_it() {
    let mut c = chain("blacklist");
    let good = c.extend(GENESIS, 2, 2, 1, 1); // 2, 3
    assert_eq!(c.switch(), Some(good[1]));
    // A longer fork whose second block fails.
    let b2 = block(&GENESIS, 2, 1, 0, 2);
    let b3 = block(&id_of(&b2), 3, 1, 0, 2);
    let b4 = block(&id_of(&b3), 4, 1, 0, 2);
    let b5 = block(&id_of(&b4), 5, 1, 0, 2);
    c.failing.borrow_mut().insert(id_of(&b3));
    for b in [&b2, &b3, &b4, &b5] {
        c.insert(b);
    }
    c.switch();
    // The head is the best of what is left: the old fork (3 beats the good
    // prefix 2' of the bad fork).
    assert_eq!(c.head(), good[1]);
    assert_eq!(c.db.last_rejected.as_ref().map(|r| r.0), Some(id_of(&b3)));
    assert!(c.db.last_rejected.as_ref().unwrap().1.contains("this block fails"));
    assert!(c.db.get_state(&id_of(&b3)).unwrap().invalid);
    assert!(c.db.get_state(&id_of(&b4)).unwrap().invalid);
    assert!(c.db.get_state(&id_of(&b5)).unwrap().invalid);
    assert!(!c.db.get_state(&id_of(&b2)).unwrap().invalid);
    // The good prefix was executed; nothing after the failure was.
    assert!(c.db.get_state(&id_of(&b2)).unwrap().revision.is_some());
    assert!(c.db.get_state(&id_of(&b4)).unwrap().revision.is_none());
    // A later child of an invalid block is invalid on arrival and changes
    // nothing.
    let b6 = block(&id_of(&b5), 6, 1, 0, 2);
    assert_eq!(c.insert(&b6), (Some(id_of(&b6)), true));
    assert!(c.db.get_state(&id_of(&b6)).unwrap().invalid);
    assert_eq!(c.switch(), None);
    // The same block again is "already known": the bad copy stays (as in
    // the C++; a node gets rid of it by restarting).
    assert_eq!(c.insert(&b3), (Some(id_of(&b3)), false));
    assert_eq!(c.switch(), None);
    // Making an invalid block the root of fork choice is a consensus failure.
    assert_eq!(
        c.db.set_subtree(&id_of(&b4), "test"),
        Err(ForkError::ConsensusFailure)
    );
    // The chain goes on from the good fork.
    let more = c.extend(good[1], 4, 1, 1, 1);
    assert_eq!(c.switch(), Some(more[0]));
}

#[test]
fn commit_is_clamped_and_confines_fork_choice() {
    let mut c = chain("commit");
    let a = c.extend(GENESIS, 2, 6, 1, 1); // 2..7
    c.switch();
    // Two forks that are not the best chain: one from genesis, one from
    // block 4.
    let b = c.extend(GENESIS, 2, 2, 1, 2); // 2', 3'
    let d = c.extend(a[2], 5, 2, 1, 3); // 5', 6' on 4
    assert_eq!(c.switch(), None);
    assert_eq!(c.db.commit_index(), 1);
    assert_eq!(c.db.commit(5), Ok(true));
    assert_eq!(c.db.commit_index(), 5);
    // Never back, never past the head.
    assert_eq!(c.db.commit(3), Ok(false));
    assert_eq!(c.db.commit_index(), 5);
    assert_eq!(c.db.commit(100), Ok(true));
    assert_eq!(c.db.commit_index(), 7);
    // Fork choice is confined to the descendants of the committed block: a
    // block that extends a fork from below it is outside the tree, however
    // long that fork gets.
    let d7 = block(&d[1], 7, 1, 0, 3);
    let d8 = block(&id_of(&d7), 8, 1, 0, 3);
    assert_eq!(c.insert(&d7), (None, false), "at the commit index: ignored");
    assert_eq!(c.insert(&d8), (None, false), "its parent is missing");
    assert_eq!(c.switch(), None);
    assert_eq!(c.head(), a[5]);
    // gc: what is before the irreversible block and what forked from it.
    let removed = c.db.gc().unwrap();
    for id in a[..5].iter().chain(&b).chain(&d) {
        assert!(removed.contains(id));
        assert!(c.db.get_state(id).is_none());
        assert!(c.db.get(id).unwrap().is_none());
    }
    assert!(c.db.get_state(&a[5]).is_some(), "the irreversible block stays");
    assert_eq!(c.db.num_blocks(), 1);
    // The chain goes on.
    let more = c.extend(a[5], 8, 2, 1, 1);
    assert_eq!(c.switch(), Some(more[1]));
}

#[test]
fn gc_removes_a_fork_at_and_above_the_irreversible_block() {
    let mut c = chain("gc");
    let a = c.extend(GENESIS, 2, 6, 1, 1); // 2..7
    c.switch();
    let d = c.extend(a[2], 5, 2, 1, 3); // 5', 6' on 4
    assert_eq!(c.db.commit(5), Ok(true));
    let removed = c.db.gc().unwrap();
    // 5' is at the irreversible height and not the irreversible block; 6'
    // builds on a block that is gone.
    assert!(removed.contains(&d[0]) && removed.contains(&d[1]));
    assert!(c.db.get_state(&a[3]).is_some());
    assert!(c.db.get_state(&a[4]).is_some() && c.db.get_state(&a[5]).is_some());
    assert_eq!(c.db.num_blocks(), 3);
    assert_eq!(c.head(), a[5]);
}

#[test]
fn a_committed_subtree_root_makes_a_shorter_fork_the_head() {
    // What `cft::on_accept_block_header` and `bft::on_commit` do with a
    // block that consensus made irreversible on another fork: set_subtree,
    // then the head moves to that fork although it is the worse one.
    let mut c = chain("subtree");
    let a = c.extend(GENESIS, 2, 5, 1, 1); // 2..6, the head
    assert_eq!(c.switch(), Some(a[4]));
    let b = c.extend(GENESIS, 2, 2, 1, 2); // 2', 3'
    assert_eq!(c.switch(), None);
    c.db.set_subtree(&b[1], "committed by a quorum of producers").unwrap();
    assert_eq!(c.switch(), Some(b[1]));
    assert_eq!(c.db.get_head().blockNum, 3);
    assert!(c.db.in_best_chain(&Xid { id: b[0], num: 2 }));
    // The old fork is still known, but only descendants of the root count.
    assert!(c.db.get_state(&a[4]).is_some());
    let a7 = block(&a[4], 7, 1, 0, 1);
    c.insert(&a7);
    assert_eq!(c.switch(), None);
    // After a commit on the new fork, switching to the old one would be two
    // conflicting forks confirmed.
    assert_eq!(c.db.commit(3), Ok(true));
    assert_eq!(
        c.db.set_subtree(&a[1], "test").and_then(|()| {
            c.db.async_switch_fork(&mut |_, _| Ok(())).map(|_| ())
        }),
        Err(ForkError::ConsensusFailure)
    );
}

#[test]
fn ancestors() {
    let mut c = chain("ancestors");
    let a = c.extend(GENESIS, 2, 4, 1, 1); // 2..5
    c.switch();
    let b = c.extend(a[1], 4, 1, 1, 2); // 4' on 3
    let x = |id: &Checksum256| Xid::of(*id);
    assert!(c.db.is_ancestor(&x(&a[0]), &x(&a[3])).unwrap());
    assert!(c.db.is_ancestor(&x(&a[3]), &x(&a[3])).unwrap());
    assert!(!c.db.is_ancestor(&x(&a[3]), &x(&a[0])).unwrap());
    assert!(c.db.is_ancestor(&x(&a[1]), &x(&b[0])).unwrap());
    assert!(!c.db.is_ancestor(&x(&a[2]), &x(&b[0])).unwrap());
    // The last block of the best chain a block builds on.
    assert_eq!(c.db.get_common_ancestor(&x(&a[3])).unwrap(), x(&a[3]));
    assert_eq!(c.db.get_common_ancestor(&x(&b[0])).unwrap(), x(&a[1]));
    // A block above the head: its ancestor at the head's height.
    let far = c.extend(a[3], 6, 3, 1, 1);
    assert_eq!(c.db.get_common_ancestor(&x(&far[2])).unwrap(), x(&a[3]));
    assert!(c.db.get_common_ancestor(&Xid { id: [7u8; 32], num: 3 }).is_err());
    assert_eq!(c.db.get_prev_id(&a[1]).unwrap(), a[0]);
    assert_eq!(c.db.get_ancestor(a[3], 3).unwrap(), a[0]);
    assert!(c.db.get_prev_id(&[7u8; 32]).is_err());
}

#[test]
fn commit_from_the_accept_callback_is_clamped_to_the_old_head() {
    // `on_accept_block` runs while the fork is being executed, when the
    // head is still the block the switch started from: a block that commits
    // itself (a single producer's) is committed when the *next* block is
    // accepted. This is why a C++ follower's irreversible block is one
    // behind its head on a single-producer chain.
    let mut c = chain("clamp");
    let mut prev = GENESIS;
    let mut commits = Vec::new();
    for num in 2..6 {
        let b = block(&prev, num, 1, num, 1); // commitNum = its own number
        prev = id_of(&b);
        c.insert(&b);
        c.db
            .async_switch_fork(&mut |db, state| {
                db.commit(state.info.header.commitNum).map(|_| ())
            })
            .unwrap();
        commits.push(c.db.commit_index());
        assert_eq!(c.db.get_head().blockNum, num);
    }
    assert_eq!(commits, vec![1, 2, 3, 4]);
}

/// Rust only (`SystemContext::verify_transaction_proofs`): a node that
/// takes the producers' word does not verify the proofs of a received
/// block's transactions; every other node does. That a transaction has as
/// many proofs as claims is checked by both.
#[test]
fn a_node_that_trusts_the_producers_does_not_verify_transaction_proofs() {
    use psibase::{Claim, SignedTransaction, Transaction};
    use psinode_native::block_context::BlockContext;
    use psinode_native::fork_db::validate_transaction_signatures;

    let c = chain("trusts-producers");
    let system_context = c.db.system_context().clone();
    let revision = c
        .db
        .get_head_state()
        .revision
        .clone()
        .expect("the state before genesis");
    let bc = BlockContext::new(&system_context, revision.clone(), c.db.writer().clone(), false).unwrap();
    let signed = |claims: usize, proofs: usize| SignedTransaction {
        transaction: psio::pssz::Nested::new(&Transaction {
            claims: vec![
                Claim {
                    // No such service: nothing can verify this claim.
                    service: AccountNumber::new(7),
                    rawData: vec![1],
                };
                claims
            ],
            ..Default::default()
        })
        .unwrap(),
        proofs: vec![vec![2]; proofs],
        subjectiveData: None,
    };
    let block_of = |trx: SignedTransaction| {
        let mut block = Block { proofs: Some(Vec::new()), ..Default::default() };
        block.push(trx);
        block
    };
    let validate = |block: &Block| validate_transaction_signatures(&system_context, &bc, block, &revision);

    let refuses_a_missing_proof = || {
        let error = validate(&block_of(signed(1, 0))).err().expect("refused");
        assert!(error.to_string().contains("proofs and claims must have same size"), "{error}");
    };
    // A full node: the proof is verified, and cannot be.
    assert!(system_context.verifies_transaction_proofs());
    assert!(validate(&block_of(signed(1, 1))).is_err());
    refuses_a_missing_proof();
    // A node that trusts the producers (there is no way back): not looked at.
    // A block without its proofs section: a node that verifies proofs
    // refuses it, whatever its transactions claim.
    let without = |trx: SignedTransaction| block_of(trx).without_proofs();
    for claims in [0, 1] {
        let error = validate(&without(signed(claims, claims))).unwrap_err();
        assert_eq!(error.to_string(), "block has no proofs section");
    }
    system_context.trust_producers_for_transaction_proofs();
    assert!(!system_context.verifies_transaction_proofs());
    assert_eq!(validate(&block_of(signed(1, 1))).unwrap().len(), 0);
    // Still, where the section is there: a proof for every claim.
    refuses_a_missing_proof();
    // And the block without the section is taken.
    assert_eq!(validate(&without(signed(1, 1))).unwrap().len(), 0);
    // Sections of different lengths are no block, for either node.
    let mut short = block_of(signed(0, 0));
    short.subjectiveData.clear();
    assert_eq!(validate(&short).unwrap_err().to_string(), "block sections differ in length");
}

/// A node verifies the proofs of received blocks unless it was started to
/// take blocks without them (`psinode --block-proofs none`, or a program
/// that links the node): nothing in this crate gives up the verification by
/// itself.
#[test]
fn a_node_verifies_transaction_proofs_unless_it_was_started_not_to() {
    let c = chain("verifies");
    assert!(c.db.system_context().verifies_transaction_proofs());
    let setter = "trust_producers_for_transaction_proofs()";
    for (name, source) in [
        ("fork_db.rs", include_str!("../src/fork_db.rs")),
        ("block_context.rs", include_str!("../src/block_context.rs")),
        ("transaction_context.rs", include_str!("../src/transaction_context.rs")),
    ] {
        assert!(!source.contains(setter), "{name} calls the setter");
    }
}

/// Which blocks a node in catch-up takes on their hash links: those ten
/// seconds old or older by their header's time.
#[test]
fn a_block_is_of_the_past_from_ten_seconds() {
    use psinode_native::fork_db::old_enough;
    let now = 1_800_000_000_000_000i64;
    assert!(!old_enough(now - 9_900_000, now));
    assert!(!old_enough(now - 9_999_999, now));
    assert!(old_enough(now - 10_000_000, now));
    assert!(old_enough(now - 10_100_000, now));
    // A header from the future, and times at the ends of the range.
    assert!(!old_enough(now + 60_000_000, now));
    assert!(!old_enough(i64::MAX, now));
    assert!(old_enough(i64::MIN, now));
}
