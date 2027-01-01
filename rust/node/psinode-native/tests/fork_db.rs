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
                Ok(prev
                    .revision
                    .clone()
                    .expect("the block before was executed"))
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
        // The states of these tests hold no row of the deployment tree.
        deploymentRoot: Some(psibase::deployments::empty()),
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
    fn extend(
        &mut self,
        previous: Checksum256,
        from: u32,
        count: u32,
        term: u32,
        salt: u64,
    ) -> Vec<Checksum256> {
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

const GENESIS: Checksum256 = Checksum256([0u8; 32]);

#[test]
fn a_new_chain() {
    let c = chain("new");
    assert_eq!(c.head(), GENESIS);
    assert_eq!(c.db.get_head().blockNum, 1);
    assert_eq!(c.db.commit_index(), 1);
    assert_eq!(c.db.get_block_id(1).unwrap(), GENESIS);
    assert!(c.db.in_best_chain(&Xid {
        id: GENESIS,
        num: 1
    }));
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
    let orphan = block(&[9u8; 32].into(), 5, 1, 0, 1);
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
    assert_eq!(
        c.db.get_block_id(3).unwrap(),
        GENESIS,
        "nothing at 3 on the new best chain"
    );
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
    assert!(c
        .db
        .last_rejected
        .as_ref()
        .unwrap()
        .1
        .contains("this block fails"));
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
    assert!(
        c.db.get_state(&a[5]).is_some(),
        "the irreversible block stays"
    );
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
    c.db.set_subtree(&b[1], "committed by a quorum of producers")
        .unwrap();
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
        c.db.set_subtree(&a[1], "test")
            .and_then(|()| { c.db.async_switch_fork(&mut |_, _| Ok(())).map(|_| ()) }),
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
    assert!(c
        .db
        .get_common_ancestor(&Xid {
            id: [7u8; 32].into(),
            num: 3
        })
        .is_err());
    assert_eq!(c.db.get_prev_id(&a[1]).unwrap(), a[0]);
    assert_eq!(c.db.get_ancestor(a[3], 3).unwrap(), a[0]);
    assert!(c.db.get_prev_id(&[7u8; 32].into()).is_err());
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
        c.db.async_switch_fork(&mut |db, state| db.commit(state.info.header.commitNum).map(|_| ()))
            .unwrap();
        commits.push(c.db.commit_index());
        assert_eq!(c.db.get_head().blockNum, num);
    }
    assert_eq!(commits, vec![1, 2, 3, 4]);
}

/// Rust only (`SystemContext::verify_transaction_proofs`): a node that
/// takes the producers' word takes a block that comes without its proofs
/// section, which every other node refuses; and it loads and runs no code
/// of a claim. What reads only the transaction and the chain's rows is
/// asked by both kinds (doc/consensus/claims-build.md, 4.3): here, on a
/// state that holds no block, that a transaction with a claim or a proof
/// names a block the chain holds. That is asked BEFORE its proofs are
/// counted against its claims (B0 before B0a), and the door of a block
/// asks nothing of a transaction before the check: so on this state a
/// transaction whose proofs are not as many as its claims is refused
/// for the block it names. (The count itself is held on chains with
/// blocks, in the first of the two tests named below.)
///
/// On this state no claim is come to: every transaction with a claim is
/// refused for the block it names. What is asked of the claims themselves
/// (that each names code the chain holds), the budget, and that such a
/// node runs no code of a claim, are held on chains with blocks, in
/// `native_functions.rs`:
/// `a_node_that_runs_no_code_of_a_claim_holds_a_block_to_the_rules_that_need_no_run`
/// and `every_block_a_node_is_given_is_held_to_the_rules_that_need_no_run`,
/// where a block whose claim names code nobody holds is REFUSED by such a
/// node, and where the runs it makes are counted: none.
#[test]
fn a_node_that_trusts_the_producers_takes_blocks_without_proofs_and_asks_what_needs_none() {
    use psibase::{Claim, SignedTransaction, Transaction};
    use psinode_native::block_context::BlockContext;
    use psinode_native::fork_db::validate_transaction_signatures;

    let c = chain("trusts-producers");
    let system_context = c.db.system_context().clone();
    let revision =
        c.db.get_head_state()
            .revision
            .clone()
            .expect("the state before genesis");
    let bc = BlockContext::new(
        &system_context,
        revision.clone(),
        c.db.writer().clone(),
        false,
    )
    .unwrap();
    let signed = |claims: usize, proofs: usize| SignedTransaction {
        transaction: psio::pssz::Nested::new(&Transaction {
            claims: vec![
                Claim {
                    // Code no chain holds. No check comes to it here: the
                    // block the transaction names is asked first.
                    verifier: [7; 32].into(),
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
        let mut block = Block {
            proofs: Some(Vec::new()),
            ..Default::default()
        };
        block.push(trx);
        block
    };
    let validate =
        |block: &Block| validate_transaction_signatures(&system_context, &bc, block, &revision);

    let names_no_block = |block: &Block| {
        assert_eq!(
            validate(block).unwrap_err().to_string(),
            "the transaction names a block this chain does not hold"
        );
    };
    // (a claim with no proof, a proof with no claim, two claims and one
    // proof: the block is asked before the count)
    let names_no_block_whatever_its_proofs = || {
        names_no_block(&block_of(signed(1, 0)));
        names_no_block(&block_of(signed(0, 1)));
        names_no_block(&block_of(signed(2, 1)));
    };
    // A node that checks: a transaction with a claim names a block this
    // state does not hold, with a proof for its claim and without.
    assert!(system_context.verifies_transaction_proofs());
    names_no_block(&block_of(signed(1, 1)));
    names_no_block_whatever_its_proofs();
    // A block without its proofs section: a node that verifies proofs
    // refuses it, whatever its transactions claim.
    let without = |trx: SignedTransaction| block_of(trx).without_proofs();
    for claims in [0, 1] {
        let error = validate(&without(signed(claims, claims))).unwrap_err();
        assert_eq!(error.to_string(), "block has no proofs section");
    }
    // A node that trusts the producers (there is no way back) loads and
    // runs no code of a claim, and asks what reads only the transaction
    // and the chain's rows: the block a transaction with a claim names is
    // held, whether the block came with its proofs section or without.
    system_context.trust_producers_for_transaction_proofs();
    assert!(!system_context.verifies_transaction_proofs());
    names_no_block(&block_of(signed(1, 1)));
    names_no_block(&without(signed(1, 1)));
    // The same where the section is there and the proofs are not as
    // many as the claims.
    names_no_block_whatever_its_proofs();
    // And a block whose transaction has no claim is taken, with the
    // section and without.
    assert_eq!(validate(&block_of(signed(0, 0))).unwrap().0.len(), 0);
    assert_eq!(validate(&without(signed(0, 0))).unwrap().0.len(), 0);
    // Sections of different lengths are no block, for either node.
    let mut short = block_of(signed(0, 0));
    short.subjectiveData.clear();
    assert_eq!(
        validate(&short).unwrap_err().to_string(),
        "block sections differ in length"
    );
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
        (
            "transaction_context.rs",
            include_str!("../src/transaction_context.rs"),
        ),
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

/// A socket of another thread that a held answer is for.
struct Waiting(psinode_native::socket::SocketBase);

impl psinode_native::socket::Socket for Waiting {
    fn base(&self) -> &psinode_native::socket::SocketBase {
        &self.0
    }
    fn can_auto_close(&self) -> bool {
        true
    }
    fn send(
        self: Rc<Self>,
        _writer: &psinode_native::db::Writer,
        _data: &[u8],
        _flags: u32,
    ) -> psinode_native::Result<()> {
        Ok(())
    }
    fn info(&self) -> psibase::SocketInfo {
        psibase::SocketInfo::HttpSocketInfo(psibase::HttpSocketInfo {
            endpoint: None,
            tls: None,
        })
    }
}

/// What a block's `onBlock` answers to a request is held until the block is
/// this node's head, and a request whose answer was made in a block that
/// never became the head is told `lost`, by the node, when another block
/// is the head at that number (gofractally/psibase#2419,
/// `packages/system/Transact/PUSH-LEVELS.md`: status 503,
/// `{"outcome":"lost",...}`).
///
/// Here, and not in a test of a running node: a block's callbacks have run
/// and the block is not published only when the block fails after them (its
/// id is not the one its header gives, the store refuses its state) or
/// when a node that catches up leaves it unpublished and then changes
/// fork. Neither can be asked of a live node from outside. The test
/// executor stands for the block's execution: it answers the request that
/// waits for the block, as `onBlock` does between `hold_for_block` and
/// `end_block_hold` (`BlockContext::write_revision`), and then says whether
/// the block failed. What is tested is the node's own part:
/// `ForkDb::release_block_hold` at each publication of a head, the chain
/// it walks to tell the blocks of the head from the others, and
/// `lost_reply`.
#[test]
fn a_reply_from_a_block_that_does_not_become_the_head_is_lost() {
    use psinode_native::fork_db::lost_reply;
    use psinode_native::socket::{thread_socket_base, Foreign, Socket, SocketRouter, Sockets};
    use std::collections::BTreeMap;
    use std::sync::mpsc;

    let scratch = Scratch::new("fork-db-lost-reply");
    let config = DatabaseConfig::with_sizes(1 << 26);
    let shared = SharedDatabase::open(scratch.path(), &config, OpenMode::CreateNew).unwrap();
    let system_context = Rc::new(SystemContext::new(
        shared.clone(),
        WasmCache::new(4, None).unwrap(),
    ));
    let sockets = Sockets::new(shared.clone()).unwrap();
    *system_context.sockets.borrow_mut() = Some(sockets.clone());
    let router = SocketRouter::new();
    sockets.attach_router(router.clone());
    let (post, inbox) = mpsc::channel::<Foreign>();
    router
        .register(1, Box::new(move |op| post.send(op).is_ok()))
        .unwrap();

    // Three requests wait, each on a socket of the thread that serves HTTP.
    let share = shared.share();
    let (go, steps) = mpsc::channel::<()>();
    let (said, heard) = mpsc::channel::<Vec<i32>>();
    let owner = std::thread::spawn({
        let router = router.clone();
        move || {
            let shared = share.attach().unwrap();
            let writer = shared.create_writer();
            let theirs = Sockets::new_thread(shared.clone(), thread_socket_base(1));
            theirs.attach_router(router);
            let waiting: Vec<Rc<Waiting>> = (0..3)
                .map(|_| Rc::new(Waiting(psinode_native::socket::SocketBase::new())))
                .collect();
            for socket in &waiting {
                let socket: Rc<dyn Socket> = socket.clone();
                theirs.add(&writer, &socket, None, None).unwrap();
            }
            said.send(waiting.iter().map(|s| s.base().id.get()).collect())
                .unwrap();
            steps.recv().unwrap();
            for socket in &waiting {
                theirs.remove_socket(&writer, &**socket).unwrap();
            }
            theirs.shutdown();
        }
    });
    let fds = heard.recv().unwrap();

    // Which request a block answers, and with what; which blocks fail
    // after they have answered.
    let answers: Rc<RefCell<BTreeMap<Checksum256, (i32, &'static str)>>> = Rc::default();
    let failing: Rc<RefCell<BTreeSet<Checksum256>>> = Rc::default();
    let mut db = ForkDb::new_for_test(system_context, {
        let answers = answers.clone();
        let failing = failing.clone();
        let sockets = sockets.clone();
        let writer = shared.create_writer();
        Box::new(move |prev, block| {
            let id = psibase::block_id(&block.block.header);
            if let Some((fd, text)) = answers.borrow().get(&id) {
                sockets.hold_for_block(block.block.header.blockNum, id);
                assert_eq!(
                    sockets
                        .send(&writer, *fd, text.as_bytes(), 0, None)
                        .unwrap(),
                    0
                );
                sockets.end_block_hold();
            }
            if failing.borrow().contains(&id) {
                Err(psinode_native::Error::msg("the test says this block fails"))
            } else {
                Ok(prev
                    .revision
                    .clone()
                    .expect("the block before was executed"))
            }
        })
    })
    .unwrap();
    db.set_term(1);
    let sent = |inbox: &mpsc::Receiver<Foreign>| -> Vec<(i32, Vec<u8>)> {
        inbox
            .try_iter()
            .filter_map(|op| match op {
                Foreign::Send { fd, data, .. } => Some((fd, data)),
                Foreign::Flags { .. } => None,
            })
            .collect()
    };
    // What had reached the sockets when each block was accepted: that is
    // after its execution and before it is published as the head.
    let before_publication: Rc<RefCell<Vec<(u32, usize)>>> = Rc::default();
    let switch =
        |db: &mut ForkDb, inbox: &mpsc::Receiver<Foreign>, seen: &mut Vec<(i32, Vec<u8>)>| {
            let before_publication = before_publication.clone();
            let head = db
                .async_switch_fork(&mut |_, state| {
                    seen.extend(sent(inbox));
                    before_publication
                        .borrow_mut()
                        .push((state.block_num(), seen.len()));
                    Ok(())
                })
                .unwrap()
                .map(|info| info.blockId);
            seen.extend(sent(inbox));
            head
        };
    let mut seen: Vec<(i32, Vec<u8>)> = Vec::new();

    // Block 2 answers the first request. The answer is not sent while the
    // block is executed, and is sent when the block is the head.
    let b2 = block(&GENESIS, 2, 1, 0, 1);
    answers
        .borrow_mut()
        .insert(id_of(&b2), (fds[0], "in block 2"));
    db.insert_block(b2.clone()).unwrap();
    assert_eq!(switch(&mut db, &inbox, &mut seen), Some(id_of(&b2)));
    assert_eq!(*before_publication.borrow(), vec![(2, 0)]);
    assert_eq!(seen, vec![(fds[0], b"in block 2".to_vec())]);
    assert_eq!(sockets.block_hold_len(), 0);

    // A block 3 answers the second request and then fails: it is never
    // the head. Nothing is said yet: the head is still below it, and the
    // request goes on waiting.
    let lost3 = block(&id_of(&b2), 3, 1, 0, 2);
    answers
        .borrow_mut()
        .insert(id_of(&lost3), (fds[1], "in the block 3 that failed"));
    failing.borrow_mut().insert(id_of(&lost3));
    db.insert_block(lost3.clone()).unwrap();
    switch(&mut db, &inbox, &mut seen);
    assert_eq!(*db.get_head_state().block_id(), id_of(&b2));
    assert!(db.get_state(&id_of(&lost3)).unwrap().invalid);
    assert_eq!(seen.len(), 1);
    assert_eq!(sockets.block_hold_len(), 1);

    // Another block 3 answers the third request and becomes the head. The
    // second request is told `lost`, in place of the answer that named a
    // block this node does not have; the third is sent its own.
    let b3 = block(&id_of(&b2), 3, 1, 0, 3);
    answers
        .borrow_mut()
        .insert(id_of(&b3), (fds[2], "in block 3"));
    db.insert_block(b3.clone()).unwrap();
    assert_eq!(switch(&mut db, &inbox, &mut seen), Some(id_of(&b3)));
    assert_eq!(before_publication.borrow().last(), Some(&(3, 1)));
    assert_eq!(
        seen[1..],
        [(fds[1], lost_reply()), (fds[2], b"in block 3".to_vec())]
    );
    assert_eq!(sockets.block_hold_len(), 0);
    // What `lost` is on the wire.
    let reply: psibase::HttpReply = psio::from_pssz(&seen[1].1).unwrap();
    assert_eq!(reply.status, 503);
    assert_eq!(reply.contentType, "application/json");
    let body: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
    assert_eq!(body["outcome"], "lost");
    assert!(body["error"]
        .as_str()
        .is_some_and(|words| !words.is_empty()));
    assert_eq!(body.as_object().unwrap().len(), 2);

    // Later heads say nothing more to anybody.
    let b4 = block(&id_of(&b3), 4, 1, 0, 3);
    db.insert_block(b4.clone()).unwrap();
    assert_eq!(switch(&mut db, &inbox, &mut seen), Some(id_of(&b4)));
    assert_eq!(seen.len(), 3);

    go.send(()).unwrap();
    owner.join().unwrap();
}

/// A HEADER WITHOUT THE ROOT OF THE DEPLOYMENT TREE IS REFUSED WHERE IT IS
/// READ, AND ITS BLOCK IS NEVER EXECUTED: a chain's first block and a
/// later one alike. The block gets no state. The fork database knows the
/// block itself by then, as it knows any block whose header it refuses,
/// so the same block sent again is skipped: it has no state still.
/// (This file's executor computes no root: which root a block must have is
/// `tests/deployment_root.rs`.)
#[test]
fn a_header_without_the_deployment_root_is_refused_before_execution() {
    const NO_ROOT: &str = "the header has no deploymentRoot";
    // What is left of a block whose header was refused: the block is
    // known and has no state, also when it is sent again.
    fn known_without_a_state(c: &mut Chain, block: &SignedBlock) {
        let id = id_of(block);
        for sent_again in [false, true] {
            if sent_again {
                assert_eq!(c.db.insert_block(block.clone()), Ok((None, false)));
            }
            assert!(c.db.get(&id).unwrap().is_some(), "the block is known");
            assert!(c.db.get_state(&id).is_none(), "the block has no state");
        }
    }
    let mut c = chain("no-root");
    let mut first = block(&GENESIS, 2, 1, 0, 1);
    first.block.header.deploymentRoot = None;
    let error =
        c.db.insert_block(first.clone())
            .expect_err("a first block without the root was taken");
    assert!(error.to_string().contains(NO_ROOT), "{error}");
    known_without_a_state(&mut c, &first);
    first.block.header.deploymentRoot = Some(psibase::deployments::empty());
    let id = id_of(&first);
    assert_eq!(c.insert(&first), (Some(id), true));

    let mut next = block(&id, 3, 1, 0, 1);
    next.block.header.deploymentRoot = None;
    let error =
        c.db.insert_block(next.clone())
            .expect_err("a block without the root was taken");
    assert!(error.to_string().contains(NO_ROOT), "{error}");
    known_without_a_state(&mut c, &next);
    next.block.header.deploymentRoot = Some([4; 32].into());
    assert_eq!(c.insert(&next), (Some(id_of(&next)), true));
}
