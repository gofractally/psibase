//! A producer's message that names no block (a vote, a confirmation, a
//! view change) is checked at the head, by the verify services of the
//! producer set in which the producer has the message's claim: the
//! current set, or the one that is coming while a change is pending
//! (`Node::check_signature_at_head`, `ForkDb::verify_at_head`). Under a
//! claim that neither set has for the producer the message is refused,
//! whatever a verify service would say of the key.
//!
//! `joint.rs` shows that producers' messages under their coming claims
//! are taken: a change to keys ends only if they are. It cannot show
//! WHICH set's services were asked, because its stand-in for a verify
//! service accepts everything, and because the two sets of a change of
//! producers have the same services (doc/consensus/header-v2.md, L5: a
//! change is of the producers or of the services, not of both). And
//! `routing.rs` shows a service's message for the producers dropped under
//! a claim that is not the producer's, by the check of the schedule that
//! is made of that one kind of message before any signature is looked
//! at.
//!
//! Here the stand-in TELLS KEYS APART (it accepts one key and no other),
//! and the two sets have different services in the two ways a chain can
//! come to that:
//!
//! * a chain's first change, which sets producers and services together:
//!   the current set has no service at all, the coming one has the
//!   service of its producer's key;
//! * a change of the services alone, by which the code of a verify
//!   service is replaced: both sets have the same producer under the
//!   same claim, and each set's code takes another key.
//!
//! The message is a vote that grants nothing, of term 0, handed to the
//! node as a peer's: once its signature is checked the node has no use
//! for it, so the head and the sets stay as they are from one message to
//! the next. What the node made of it is read off its own counts of
//! messages verified and dropped; the reason, off the function the
//! node's check asks, with the same bytes.

use crate::harness::*;
use psibase::{
    AccountNumber, Action, Claim, CodeRow, ConsensusData, GenesisActionData, GenesisService,
    MethodNumber, SignedTransaction, Tapos, TimePointSec, Transaction,
};
use psinode_native::fork_db::ProducerSet;
use psinode_net::{Message, RequestVoteResponse, SignedMessage};
use std::rc::Rc;
use std::sync::Arc;

/// Two keys of `verify-x`.
const ONE: [u8; 8] = *b"key: one";
const TWO: [u8; 8] = *b"key: two";

/// What the node's prover signs with for `verify-x`. The stand-in reads
/// the key, not the signature.
const SIGNED: &[u8] = b"signed";

/// What a claim's code that did not accept is answered with
/// (`psinode_native::execution_context::CLAIM_NOT_ACCEPTED`).
const NOT_ACCEPTED: &str = "the claim's code did not accept the proof";

fn key(key: [u8; 8]) -> Claim {
    Claim {
        service: account("verify-x"),
        rawData: key.to_vec(),
    }
}

/// The code of a verify service that takes ONE KEY: it accepts (the one
/// byte 01: a claim's code accepts in no other way) a claim whose key is
/// exactly these eight bytes, and returns nothing for any other claim,
/// whatever the proof is.
fn takes_only(key: [u8; 8]) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01")
  ;; (its arguments are placed at 1024: a packed `VerifyArgs`)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64) (param $args i32) (param $size i32)
    (local $claim i32) (local $end i32) (local $key i32)
    ;; After the size of the fixed part (4 bytes) and the hash (32): where
    ;; the claim begins and where the proof does, from the fixed part on
    (local.set $claim (i32.add (i32.add (local.get $args) (i32.const 4))
      (i32.load align=1 (i32.add (local.get $args) (i32.const 36)))))
    (local.set $end (i32.add (i32.add (local.get $args) (i32.const 4))
      (i32.load align=1 (i32.add (local.get $args) (i32.const 40)))))
    ;; In the claim, after the size of its fixed part (4) and the service
    ;; (8): where the key begins. It ends where the claim does.
    (local.set $key (i32.add (i32.add (local.get $claim) (i32.const 4))
      (i32.load align=1 (i32.add (local.get $claim) (i32.const 12)))))
    (if (i32.eq (i32.sub (local.get $end) (local.get $key)) (i32.const 8))
      (then
        (if (i64.eq (i64.load align=1 (local.get $key)) (i64.const {key}))
          (then (call $setRetval (i32.const 0) (i32.const 1))))))))"#,
        key = i64::from_le_bytes(key)
    ))
    .unwrap()
}

/// One producer, `a`, under this key of `verify-x`.
fn a_under(key_of_a: [u8; 8]) -> ConsensusData {
    ConsensusData::CftConsensus(psibase::CftConsensus {
        producers: vec![psibase::Producer {
            name: account("a"),
            auth: key(key_of_a),
            finality: None,
        }],
    })
}

/// A prover that signs for every claim of `verify-x`.
struct SignsForVerifyX;

impl psinode_prover::Prover for SignsForVerifyX {
    fn prove(&self, _data: &[u8], claim: &Claim) -> Result<Vec<u8>, psinode_prover::Error> {
        Ok(if claim.service == account("verify-x") {
            SIGNED.to_vec()
        } else {
            Vec::new()
        })
    }
    fn remove(&self, _claim: &Claim) -> bool {
        false
    }
    fn get_claims(&self, _out: &mut Vec<Claim>) {}
    fn get_claim_keys(&self, _out: &mut Vec<psibase::ClaimKey>) {}
}

/// The producer sets of node 0's head: the current one, and the one that
/// is coming if a change is pending.
fn sets(sim: &Sim) -> (Rc<ProducerSet>, Option<Rc<ProducerSet>>) {
    let state = sim.node(0).chain.get_head_state();
    (state.producers.clone(), state.next_producers.clone())
}

fn has_verify_x(set: &ProducerSet) -> bool {
    set.consensus
        .services
        .iter()
        .any(|service| service.codeNum == account("verify-x"))
}

/// What the verify services of one set say of a claim, asked by
/// themselves: of whoever the producer is, and of no message.
fn asked(sim: &Sim, set: &ProducerSet, claim: &Claim) -> Result<(), String> {
    let revision = set
        .auth_state
        .borrow()
        .as_ref()
        .expect("the set's services are loaded")
        .revision
        .clone();
    sim.node(0)
        .chain
        .verify_revision(revision, b"some bytes", claim, SIGNED)
        .map_err(|e| e.to_string())
}

/// Node 0 is handed, as a peer's, a message that names no block: from
/// `producer`, under `claim`. Whether the node took it, and if not why:
/// the node's counts say which, and the words are those of the check the
/// node makes of it.
fn message(sim: &mut Sim, producer: &str, claim: &Claim, signature: &[u8]) -> Result<(), String> {
    let vote = SignedMessage::new(
        &RequestVoteResponse {
            term: 0,
            candidate_id: AccountNumber::default(),
            voter_id: account(producer),
            vote_granted: false,
            signer: claim.clone(),
        },
        signature.to_vec(),
    );
    let said = sim
        .node(0)
        .chain
        .verify_at_head(&vote.signed_bytes(), account(producer), claim, signature)
        .map_err(|e| e.to_string());
    let counts = |sim: &Sim| {
        let stats = &sim.node(0).stats;
        (stats.signed_verified, stats.signed_dropped)
    };
    let before = counts(sim);
    sim.with_node(0, |node| {
        let peer = node.peers.first().expect("a peer").id;
        node.recv(peer, Message::RequestVoteResponse(vote)).unwrap();
    });
    let (verified, dropped) = (u64::from(said.is_ok()), u64::from(said.is_err()));
    assert_eq!(
        counts(sim),
        (before.0 + verified, before.1 + dropped),
        "what the node made of the message of {producer}: {said:?}"
    );
    said
}

/// The refusal of a message whose producer has its claim in neither set.
fn not_in_a_set(sim: &Sim, producer: &str) -> Result<(), String> {
    Err(format!(
        "{} is not an active producer at block {}",
        account(producer),
        psio::hex::to_hex(sim.nodes[0].head_id())
    ))
}

/// The messages that neither set lets in, where `a` has key one in a set.
/// Each is refused because no set has the claim for the producer, and
/// not by a service:
///
/// * `a` under key two;
/// * `b`, who is no producer, under key one and under key two;
/// * `a` under the claim that names no service, which needs no signature
///   and would pass any check of one.
///
/// The head is the same block after them as before: the sets a test
/// looked at are the sets the messages were checked in.
fn the_claims_of_neither_set_are_refused(sim: &mut Sim) {
    let head = sim.nodes[0].head_id();
    for (producer, claim, signature) in [
        ("a", key(TWO), SIGNED),
        ("b", key(ONE), SIGNED),
        ("b", key(TWO), SIGNED),
        ("a", Claim::default(), b"".as_slice()),
    ] {
        let refused = not_in_a_set(sim, producer);
        assert_eq!(
            message(sim, producer, &claim, signature),
            refused,
            "{producer} under {claim:?}"
        );
    }
    assert_eq!(sim.nodes[0].head_id(), head);
}

/// The boot of a chain that has `verify-x`, with this code, from its
/// first block, and these producers.
fn boot_with_verify_x(code: Vec<u8>, producers: &ConsensusData) -> Vec<SignedTransaction> {
    let signed = |transaction: &Transaction| SignedTransaction {
        transaction: psio::pssz::Nested::new(transaction).unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    };
    let genesis = GenesisActionData {
        debug: None,
        memo: String::new(),
        services: vec![
            GenesisService::of_module(
                account("transact"),
                CodeRow::IS_PRIVILEGED,
                0,
                &mock_transact(),
            ),
            GenesisService::of_module(account("verify-x"), CodeRow::IS_VERIFY, 0, &code),
        ],
    };
    let mut set_producers = set_producers_trx(producers);
    set_producers.tapos.expiration = TimePointSec::from_ticks(2);
    vec![
        signed(&Transaction {
            tapos: Tapos::default(),
            actions: vec![Action {
                sender: account("psibase"),
                service: account("psibase"),
                method: MethodNumber::from("boot"),
                rawData: psio::to_pssz(&genesis),
            }],
            claims: Vec::new(),
        }),
        signed(&set_producers),
    ]
}

/// A node `a` that nothing is running on yet, with a peer.
fn a_node(seed: u64) -> Sim {
    let mut sim = Sim::new(seed_or(seed));
    sim.add("a");
    let peer = sim.add_puppet("peer");
    sim.connect_puppet(peer, 0);
    sim
}

/// IN A CHAIN'S FIRST CHANGE A CLAIM OF THE COMING SET IS CHECKED BY THE
/// COMING SET'S SERVICES. The chain's first block names its producer, `a`
/// under a key of `verify-x`, and has the service: the one change that
/// sets both. Until it has ended the current set is the empty one a
/// chain begins with, which has no service, and the coming set has
/// `verify-x`, whose code takes the key of `a` and no other.
///
/// A message of `a` under its key is taken. Nothing but the coming set's
/// services can have said yes to it: the current set has none. (Checked
/// in the current set's alone, as it once was, every message of a coming
/// producer was dropped, and a chain whose change brought the service of
/// its own new keys stopped.) And the claims neither set has are
/// refused, each for that.
#[test]
fn in_a_chains_first_change_a_message_is_checked_by_the_coming_sets_services() {
    let mut sim = a_node(801);
    assert_eq!(
        sim.try_boot_of(0, boot_with_verify_x(takes_only(ONE), &a_under(ONE))),
        None
    );
    let (current, coming) = sets(&sim);
    let coming = coming.expect("the chain's first change is pending");
    assert_eq!(current.size(), 0, "the set a chain begins with");
    assert!(current.consensus.services.is_empty());
    assert_eq!(coming.get_claim(account("a")), Some(key(ONE)));
    assert!(has_verify_x(&coming));
    // The coming set's service tells the keys apart.
    assert_eq!(asked(&sim, &coming, &key(ONE)), Ok(()));
    assert_eq!(
        asked(&sim, &coming, &key(TWO)),
        Err(NOT_ACCEPTED.to_string())
    );

    assert_eq!(message(&mut sim, "a", &key(ONE), SIGNED), Ok(()));
    the_claims_of_neither_set_are_refused(&mut sim);
}

/// WHILE THE VERIFY SERVICES CHANGE, A CLAIM THE CURRENT SET HAS IS
/// CHECKED BY THE CURRENT SET'S SERVICES. A chain takes `verify-x`, with
/// code that takes key one, and then moves its producer to that key: two
/// changes, each ended. Then the code of `verify-x` is replaced by code
/// that takes key two. While that change is pending both sets have `a`
/// under key one, the current set's code takes key one and refuses key
/// two, and the coming set's code takes key two and refuses key one: each
/// set's services are asked by themselves to show it.
///
/// A message of `a` under key one is taken: the current set's services
/// were asked, for the coming set's would have refused it. A message of
/// `a` under key two is refused, though the coming set's code would take
/// that key: no set has it for `a`. So is a message of someone who is no
/// producer under either key, though a set's code takes each; and one of
/// `a` under no key at all.
///
/// Why it matters: a claim is what a set gives a producer, and a key is
/// good only where a set gave it. Were a claim of neither set handed to
/// some set's services to judge, whoever held a key that a verify
/// service takes could vote and confirm as any producer.
#[test]
fn while_the_verify_services_change_a_message_is_checked_by_the_current_sets_services() {
    let mut sim = a_node(802);
    sim.boot(0, &cft(&["a"]));
    sim.with_node(0, |node| {
        let keys = psinode_prover::CompoundProver::new();
        keys.add(Arc::new(SignsForVerifyX));
        node.set_prover(Arc::new(keys));
    });
    sim.run_for(secs(3));
    let building = |sim: &mut Sim| {
        let building = sim.run_until(secs(10), millis(50), |sim| sim.producing().is_some());
        assert!(building, "no block is being built:\n{}", sim.describe());
    };
    let ended = |sim: &mut Sim, what: &str, there: &dyn Fn(&ProducerSet) -> bool| {
        let ended = sim.run_until(secs(30), millis(100), |sim| {
            let (current, coming) = sets(sim);
            coming.is_none() && there(&current)
        });
        assert!(ended, "{what}:\n{}", sim.describe());
    };

    // The chain takes the service ...
    building(&mut sim);
    sim.set_verify(0, "verify-x", takes_only(ONE));
    ended(&mut sim, "the service is the chain's", &has_verify_x);
    // ... and its producer a key of it.
    building(&mut sim);
    sim.set_producers(0, &a_under(ONE));
    ended(
        &mut sim,
        "the producer has the key",
        &|set: &ProducerSet| set.get_claim(account("a")) == Some(key(ONE)),
    );
    sim.assert_progress(secs(10), 2);

    // The service's code is replaced, and the change is pending.
    building(&mut sim);
    sim.set_verify(0, "verify-x", takes_only(TWO));
    let pending = sim.run_until(secs(10), millis(50), |sim| sets(sim).1.is_some());
    assert!(pending, "no change is pending:\n{}", sim.describe());
    let (current, coming) = sets(&sim);
    let coming = coming.expect("a change is pending");
    for set in [&current, &coming] {
        assert_eq!(set.get_claim(account("a")), Some(key(ONE)));
        assert!(has_verify_x(set));
    }
    assert!(current.consensus.services != coming.consensus.services);
    // Each set's code takes its one key.
    let no = Err(NOT_ACCEPTED.to_string());
    assert_eq!(asked(&sim, &current, &key(ONE)), Ok(()));
    assert_eq!(asked(&sim, &current, &key(TWO)), no);
    assert_eq!(asked(&sim, &coming, &key(ONE)), no);
    assert_eq!(asked(&sim, &coming, &key(TWO)), Ok(()));

    assert_eq!(message(&mut sim, "a", &key(ONE), SIGNED), Ok(()));
    the_claims_of_neither_set_are_refused(&mut sim);
}
