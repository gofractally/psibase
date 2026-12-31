//! A producer's message that names no block (a vote, a confirmation, a
//! view change) is checked at the head, by the verify services of the
//! producer set in which the producer has the message's claim: the
//! current set, or the one that is coming while a change is pending
//! (`Node::check_signature_at_head`, `ForkDb::verify_at_head`). A set's
//! verify services are the code its record lists, as the state keeps it
//! for that set. Under a claim that neither set has for the producer the
//! message is refused, whatever listed code would say of the key.
//!
//! `joint.rs` shows that producers' messages under their coming claims
//! are taken: a change to keys ends only if they are. It cannot show
//! WHICH set's services were asked, because the two sets of a change of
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
//!   the current set lists no code at all, the coming one lists the code
//!   its producer's claim names;
//! * a change of the services alone. A claim names its code by the hash
//!   of the code, and the code under a producer's claim stays
//!   (doc/consensus/claims-build.md, 5.2): both sets list the code of the
//!   claim, and it is the same bytes in both. What such a change can
//!   take from the list is code that the claim's code CALLS, and listed
//!   code calls listed code only (5.4, C1). So here the claim's code
//!   calls a second code, which the current set lists and the coming set
//!   does not: the same claim is taken on the one list and refused on
//!   the other.
//!
//! The message is a vote that grants nothing, of term 0, handed to the
//! node as a peer's: once its signature is checked the node has no use
//! for it, so the head and the sets stay as they are from one message to
//! the next. What the node made of it is read off its own counts of
//! messages verified and dropped; the reason, off the function the
//! node's check asks, with the same bytes.

use crate::harness::*;
use psibase::{
    AccountNumber, Action, Checksum256, Claim, CodeRow, ConsensusData, GenesisActionData,
    GenesisService, MethodNumber, SignedTransaction, Tapos, TimePointSec, Transaction,
};
use psinode_native::fork_db::ProducerSet;
use psinode_net::{Message, RequestVoteResponse, SignedMessage};
use std::rc::Rc;
use std::sync::Arc;

/// Two keys under the code of `verify-x`.
const ONE: [u8; 8] = *b"key: one";
const TWO: [u8; 8] = *b"key: two";

/// What the node's prover signs with under the code of `verify-x`. The
/// stand-in reads the key, not the signature.
const SIGNED: &[u8] = b"signed";

/// What a claim's code that did not accept is answered with
/// (`psinode_native::execution_context::CLAIM_NOT_ACCEPTED`).
const NOT_ACCEPTED: &str = "the claim's code did not accept the proof";

/// What listed code that calls code its list does not have is answered
/// with (`psinode_native::execution_context::LISTED_CALLS_NOT_LISTED`).
const CALLS_NOT_LISTED: &str = "listed verify code calls code that is not listed";

/// What a claim is answered with that names code the set's list does not
/// have (`psinode_native::execution_context::CLAIM_CODE_NOT_LISTED`).
const CODE_NOT_LISTED: &str = "a producer's claim names code the consensus does not list";

/// The claim under the code of the hash `code` with this key.
fn key(code: &Checksum256, key: [u8; 8]) -> Claim {
    Claim {
        verifier: *code,
        rawData: key.to_vec(),
    }
}

/// Where the key of a claim lies in what the claim's code is handed, for
/// a key of eight bytes under the signature [`SIGNED`], and how many
/// bytes the code is handed then (`psibase::make_verify`: the hash that
/// names the code is not handed to it). Found by packing one.
fn handed() -> (usize, usize) {
    let mark = [0xA7; 8];
    let claim = Claim {
        verifier: [0; 32].into(),
        rawData: mark.to_vec(),
    };
    let action = psibase::make_verify(&[0; 32].into(), &claim, SIGNED);
    let handed = &action.rawData[32..];
    let key_at = handed
        .windows(8)
        .position(|bytes| bytes == mark)
        .expect("the claim is among the arguments");
    (key_at, handed.len())
}

/// The code of a verify service that takes ONE KEY: it accepts (the one
/// byte 01: a claim's code accepts in no other way) a claim whose key is
/// exactly these eight bytes, and returns nothing for any other claim.
/// The proof is not read: a proof as long as [`SIGNED`] is taken.
///
/// With `calls`, the code first calls the code of that hash, with no
/// arguments, and has no use for the answer: a call that is refused ends
/// the run.
fn takes_only(key: [u8; 8], calls: Option<&Checksum256>) -> Vec<u8> {
    let (key_at, size) = handed();
    let (callee, call) = match calls {
        Some(callee) => {
            let hash: String = callee.iter().map(|byte| format!("\\{byte:02x}")).collect();
            (
                format!(r#"(data (i32.const 2048) "{hash}")"#),
                "(drop (call $call (i64.const 0) (i64.const 0) (local.get $method) \
                 (i32.const 2048) (i32.const 32) (i64.const 0) (i32.const 512) (i32.const 16)))",
            )
        }
        None => (String::new(), ""),
    };
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01")
  {callee}
  ;; (its arguments are placed at 1024: the transaction's hash, the claim
  ;; and the proof, packed)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called")
    (param i64 i64) (param $method i64) (param $args i32) (param $size i32)
    {call}
    (if (i32.eq (local.get $size) (i32.const {size}))
      (then
        (if (i64.eq
              (i64.load align=1 (i32.add (local.get $args) (i32.const {key_at})))
              (i64.const {key}))
          (then (call $setRetval (i32.const 0) (i32.const 1))))))))"#,
        key = i64::from_le_bytes(key)
    ))
    .unwrap()
}

/// Code that accepts whatever it is handed, different for each `tag`.
fn accepts_all(tag: u32) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "tag") (result i32) (i32.const {tag}))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $setRetval (i32.const 0) (i32.const 1))))"#
    ))
    .unwrap()
}

/// One producer, `a`, under this key of the code `code`.
fn a_under(code: &Checksum256, key_of_a: [u8; 8]) -> ConsensusData {
    ConsensusData::CftConsensus(psibase::CftConsensus {
        producers: vec![psibase::Producer {
            name: account("a"),
            auth: key(code, key_of_a),
            finality: None,
        }],
    })
}

/// A prover that signs for every claim under this code.
struct SignsUnder(Checksum256);

impl psinode_prover::Prover for SignsUnder {
    fn prove(&self, _data: &[u8], claim: &Claim) -> Result<Vec<u8>, psinode_prover::Error> {
        Ok(if claim.verifier == self.0 {
            SIGNED.to_vec()
        } else {
            Vec::new()
        })
    }
    fn remove(&self, _claim: &Claim) -> bool {
        false
    }
    fn get_keys(&self, _out: &mut Vec<psinode_prover::HeldKey>) {}
    fn get_claim_keys(&self, _out: &mut Vec<psibase::ClaimKey>) {}
}

/// The producer sets of node 0's head: the current one, and the one that
/// is coming if a change is pending.
fn sets(sim: &Sim) -> (Rc<ProducerSet>, Option<Rc<ProducerSet>>) {
    let state = sim.node(0).chain.get_head_state();
    (state.producers.clone(), state.next_producers.clone())
}

/// Whether the set lists `account` as a verify service with the code of
/// the hash `code`.
fn lists(set: &ProducerSet, account_of: &str, code: &Checksum256) -> bool {
    set.consensus
        .services
        .iter()
        .any(|service| service.codeNum == account(account_of) && service.codeHash == *code)
}

/// What the verify services of one set say of a claim, asked by
/// themselves: of whoever the producer is, and of no message. They are
/// the set's list, and the state that holds its code.
fn asked(sim: &Sim, set: &ProducerSet, claim: &Claim) -> Result<(), String> {
    let listed = set
        .auth_state
        .borrow()
        .as_ref()
        .expect("the set's services are loaded")
        .listed();
    sim.node(0)
        .chain
        .verify_revision(listed, b"some bytes", claim, SIGNED)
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

/// The messages that neither set lets in, where `a` has key one under
/// the code `code` in a set. Each is refused because no set has the claim
/// for the producer, and not by a service:
///
/// * `a` under key two;
/// * `b`, who is no producer, under key one and under key two;
/// * `a` under the claim that names no code, which needs no signature and
///   would pass any check of one.
///
/// The head is the same block after them as before: the sets a test
/// looked at are the sets the messages were checked in.
fn the_claims_of_neither_set_are_refused(sim: &mut Sim, code: &Checksum256) {
    let head = sim.nodes[0].head_id();
    for (producer, claim, signature) in [
        ("a", key(code, TWO), SIGNED),
        ("b", key(code, ONE), SIGNED),
        ("b", key(code, TWO), SIGNED),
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
/// under a key of the code of `verify-x`, and has the service: the one
/// change that sets both. Until it has ended the current set is the empty
/// one a chain begins with, which lists no code, and the coming set lists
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
    let code = takes_only(ONE, None);
    // (the hash of the code as a chain's first block stores it)
    let x = psibase::CodeByHashRow::of_module(&code, 0, 0).codeHash;
    assert_eq!(
        sim.try_boot_of(0, boot_with_verify_x(code, &a_under(&x, ONE))),
        None
    );
    let (current, coming) = sets(&sim);
    let coming = coming.expect("the chain's first change is pending");
    assert_eq!(current.size(), 0, "the set a chain begins with");
    assert!(current.consensus.services.is_empty());
    assert_eq!(coming.get_claim(account("a")), Some(key(&x, ONE)));
    assert!(lists(&coming, "verify-x", &x));
    // The coming set's service tells the keys apart.
    assert_eq!(asked(&sim, &coming, &key(&x, ONE)), Ok(()));
    assert_eq!(
        asked(&sim, &coming, &key(&x, TWO)),
        Err(NOT_ACCEPTED.to_string())
    );

    assert_eq!(message(&mut sim, "a", &key(&x, ONE), SIGNED), Ok(()));
    the_claims_of_neither_set_are_refused(&mut sim, &x);
}

/// WHILE THE VERIFY SERVICES CHANGE, A CLAIM THE CURRENT SET HAS IS
/// CHECKED BY THE CURRENT SET'S SERVICES. A chain takes two verify
/// services: `verify-y`, with code that accepts whatever it is handed,
/// and `verify-x`, with code that calls the code of `verify-y` by its
/// hash and then takes key one. Its producer moves to key one under the
/// code of `verify-x`: three changes, each ended. Then the code of
/// `verify-y` is replaced by other code. No claim names the code that
/// leaves, so the change is taken; and while it is pending both sets have
/// `a` under the same claim and both list the code that claim names. The
/// current set lists the code that code calls, and the coming set does
/// not: asked by themselves, the current set's services take key one and
/// refuse key two, and the coming set's refuse both, in the words of a
/// listed call of unlisted code.
///
/// A message of `a` under key one is taken: the current set's services
/// were asked, for the coming set's would have refused it. A message of
/// `a` under key two is refused: no set has it for `a`. So is a message
/// of someone who is no producer under either key; one of `a` under no
/// key at all; and one of `a` under the code that the coming set alone
/// lists, which accepts whatever it is handed: no set has that claim for
/// `a`, though the coming set's services would take it.
///
/// Why it matters: a claim is what a set gives a producer, and a key is
/// good only where a set gave it. Were a claim of neither set handed to
/// some set's services to judge, whoever held a key that listed code
/// takes could vote and confirm as any producer.
///
/// (Before a claim named its code by the hash, this test replaced the
/// code of `verify-x` itself under the claim of `a`, and each set's code
/// took another key. That chain cannot be made any more: the code under
/// a producer's claim stays.)
#[test]
fn while_the_verify_services_change_a_message_is_checked_by_the_current_sets_services() {
    let mut sim = a_node(802);
    sim.boot(0, &cft(&["a"]));
    // (the hash of a code as the mock `transact` stores it)
    let called = accepts_all(1);
    let y = verify_hash(&called);
    let checker = takes_only(ONE, Some(&y));
    let x = verify_hash(&checker);
    let other = accepts_all(2);
    let z = verify_hash(&other);
    sim.with_node(0, |node| {
        let keys = psinode_prover::CompoundProver::new();
        keys.add(Arc::new(SignsUnder(x)));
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

    // The chain takes the code that is called ...
    building(&mut sim);
    sim.set_verify(0, "verify-y", called);
    ended(
        &mut sim,
        "the called code is listed",
        &|set: &ProducerSet| lists(set, "verify-y", &y),
    );
    // ... the code that calls it ...
    building(&mut sim);
    sim.set_verify(0, "verify-x", checker);
    ended(
        &mut sim,
        "the service is the chain's",
        &|set: &ProducerSet| lists(set, "verify-x", &x),
    );
    // ... and its producer a key under that.
    building(&mut sim);
    sim.set_producers(0, &a_under(&x, ONE));
    ended(
        &mut sim,
        "the producer has the key",
        &|set: &ProducerSet| set.get_claim(account("a")) == Some(key(&x, ONE)),
    );
    sim.assert_progress(secs(10), 2);

    // The called code is replaced, and the change is pending.
    building(&mut sim);
    sim.set_verify(0, "verify-y", other);
    let pending = sim.run_until(secs(10), millis(50), |sim| sets(sim).1.is_some());
    assert!(pending, "no change is pending:\n{}", sim.describe());
    let (current, coming) = sets(&sim);
    let coming = coming.expect("a change is pending");
    for set in [&current, &coming] {
        assert_eq!(set.get_claim(account("a")), Some(key(&x, ONE)));
        assert!(lists(set, "verify-x", &x));
    }
    assert!(lists(&current, "verify-y", &y) && !lists(&current, "verify-y", &z));
    assert!(lists(&coming, "verify-y", &z) && !lists(&coming, "verify-y", &y));
    // The current set's services take the one key. The coming set's take
    // none: the code of the claim calls code their list does not have.
    let no = Err(NOT_ACCEPTED.to_string());
    let calls_unlisted = || Err(CALLS_NOT_LISTED.to_string());
    assert_eq!(asked(&sim, &current, &key(&x, ONE)), Ok(()));
    assert_eq!(asked(&sim, &current, &key(&x, TWO)), no);
    assert_eq!(asked(&sim, &coming, &key(&x, ONE)), calls_unlisted());
    assert_eq!(asked(&sim, &coming, &key(&x, TWO)), calls_unlisted());
    // The code the coming set alone lists takes any claim under it.
    assert_eq!(
        asked(&sim, &current, &key(&z, ONE)),
        Err(CODE_NOT_LISTED.to_string())
    );
    assert_eq!(asked(&sim, &coming, &key(&z, ONE)), Ok(()));

    assert_eq!(message(&mut sim, "a", &key(&x, ONE), SIGNED), Ok(()));
    the_claims_of_neither_set_are_refused(&mut sim, &x);
    // (and a claim under the code of the coming set alone)
    let refused = not_in_a_set(&sim, "a");
    assert_eq!(message(&mut sim, "a", &key(&z, ONE), SIGNED), refused);
}
