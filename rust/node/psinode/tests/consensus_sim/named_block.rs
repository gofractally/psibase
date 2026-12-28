//! One transaction on two forks that differ at the block it names
//! (doc/consensus/claims.md: what a key signs is the id of the named block
//! and the transaction's id). The Rust form of
//! `libraries/net/test/test_named_block_forks.cpp`.
//!
//! The chain has the verify service from its first block. Two blocks of
//! one number stand on the same parent, so the slot of that number holds
//! another id on each fork. A transaction names that number and its key
//! signs for the id the first fork has there. In a block on the first
//! fork it is taken; in a block on the second, the same bytes with the
//! same proof are refused, and the block with them. The control: the same
//! transaction, its key having signed for the second fork's id, is taken
//! there. So the one thing that decides is the id in the named slot.

use crate::harness::*;
use psibase::{Checksum256, SignedTransaction, Tapos, TimePointSec, Transaction};
use psinode_prover::{PrivateKey, Prover, SoftwareProver};

/// A fixed test key (secp256k1), signing for `verify-k1`.
fn test_key() -> SoftwareProver {
    let mut secret = [0u8; 32];
    for (i, byte) in secret.iter_mut().enumerate() {
        *byte = 0x41 + i as u8;
    }
    let key = PrivateKey::from_secret(psibase::KeyType::Secp256k1, &secret, true).unwrap();
    SoftwareProver::with_key(psibase::VERIFY_K1, key).unwrap()
}

/// What the node said above info since `from` lines of it.
fn said_since(from: usize) -> String {
    warned()[from..].join("\n")
}

//          --- A --- (T signed for A)
// root
//          --- B --- (T signed for A: refused) / (T signed for B)
#[test]
fn a_transaction_is_taken_only_on_the_fork_that_has_the_block_it_was_signed_for() {
    let mut node = SingleNode::keyed(&["a", "b", "c", "d"]);

    let root = node.head_arg();
    let fork1 = make_block(&root, "b", 5);
    let fork2 = make_block(&root, "c", 6);
    assert_eq!(fork1.num(), fork2.num());
    assert_ne!(fork1.id(), fork2.id());
    let named = fork1.num();
    assert!(named >= psibase::FIRST_BLOCK);

    let key = test_key();
    // The prover knows its key by the account of the standard verifier;
    // the transaction's claim names the code that account holds, by its
    // hash
    let own = key.key();
    let claim = psibase::Claim {
        verifier: verify_k1_hash(),
        rawData: own.rawData.clone(),
    };
    // The budget one check by `verify-k1` needs under the pair this chain
    // is held to: a transaction with a claim states one
    let budget =
        psibase::signature_budget(psibase::claim_gas::DEFAULT_PAIR, &[psibase::VERIFY_K1]).unwrap();
    let transaction = |index: u8| Transaction {
        tapos: Tapos {
            expiration: TimePointSec::from_ticks(i64::from(fork1.info().header.time.ticks()) + 60),
            flags: 0,
            refBlockIndex: index,
            claimBudget: budget,
        },
        actions: Vec::new(),
        claims: vec![claim.clone()],
    };
    // The key signs the 86 bytes whose hash the verify service is handed
    let signed_for = |transaction: &Transaction, block: &Checksum256| {
        let packed = psio::to_pssz(transaction);
        let id = psibase::sha256(&packed);
        let proof = key
            .prove(&psibase::signed_hash_preimage(block, &id), &claim)
            .unwrap();
        assert!(!proof.is_empty());
        SignedTransaction {
            transaction: psio::pssz::Nested::new(transaction).unwrap(),
            proofs: vec![proof.into()],
            subjectiveData: None,
        }
    };
    let t = transaction(psibase::recent_block_slots(named).0);
    let for1 = signed_for(&t, &fork1.id());
    let for2 = signed_for(&t, &fork2.id());
    // One transaction, one id; the proofs alone differ
    assert_eq!(for1.transaction.bytes(), for2.transaction.bytes());
    assert_ne!(for1.proofs, for2.proofs);

    // The first fork, and on it the transaction signed for its block
    node.send(make_view_change("b", 5));
    node.send(make_view_change("c", 5));
    node.send_block(&fork1);
    assert_eq!(node.head_id(), fork1.id());
    let on1 = make_block_signed(&fork1, "b", 5, for1.clone());
    node.send_block(&on1);
    assert_eq!(node.head_id(), on1.id(), "{}", said_since(0));

    // The second fork: the same bytes and proof are refused there, and
    // the block that holds them is not taken
    node.send(make_view_change("b", 6));
    node.send(make_view_change("c", 6));
    node.send_block(&fork2);
    assert_eq!(node.head_id(), fork2.id());
    let before = warned().len();
    let on2 = make_block_signed(&fork2, "c", 6, for1);
    node.send_block(&on2);
    assert_eq!(node.head_id(), fork2.id());
    let refusal = said_since(before);
    assert!(
        !refusal.is_empty(),
        "the node refused a block and said nothing"
    );
    // The slot is there: the refusal is the key's, not the record's
    assert!(!refusal.contains(psibase::NAMES_NO_BLOCK), "{refusal}");

    // The control: signed for the second fork's block it is taken there
    let on2b = make_block_signed(&fork2, "c", 6, for2);
    assert_ne!(on2b.id(), on2.id());
    node.send_block(&on2b);
    assert_eq!(node.head_id(), on2b.id(), "{}", said_since(before));

    // A slot no block of this chain has written: refused, in the record's
    // own words, whatever the key signed for
    assert!(named < 100);
    let other = signed_for(&transaction(100), &on2b.id());
    let before = warned().len();
    let on3 = make_block_signed(&on2b, "c", 6, other);
    node.send_block(&on3);
    assert_eq!(node.head_id(), on2b.id());
    let refusal = said_since(before);
    assert!(refusal.contains(psibase::NAMES_NO_BLOCK), "{refusal}");
}
