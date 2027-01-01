//! The service on a tester chain: what the producers decide, who may,
//! and what is said of it.
//!
//! Run by `cargo-psibase --manifest-path <this crate's Cargo.toml> test`.
//! The service the chain runs is the one of the Producers package in the
//! package set the tester is given, not this crate as it is being
//! tested: the package is built from this crate first.
//!
//! The tests know the service from outside only: what a sender packs
//! (`door`: a method's name and its arguments in their order), the
//! records as they lie in the service's tables (read by key, in the
//! shapes written here), the chain's status record, and the events a
//! node would deliver. Each test names in its comment the fault of the
//! service it is there to catch.
#![allow(non_snake_case)]

use crate::release_fixture::*;
use p256::ecdsa::{signature::hazmat::PrehashSigner, Signature, SigningKey};
use p256::pkcs8::EncodePublicKey;
use producers_core::{
    AccountRelease, Card, Change, CodeOf, ProducersUi, Release, APPLIED, EXPIRED, NO, NONE,
    REFUSED, VOID, WITHDRAWN, YES,
};
use psibase::files_format as files;
use psibase::services::accounts::{self, NewAccountMode};
use psibase::services::{auth_delegate, auth_sig, ipfs, setcode, staged_tx, transact};
use psibase::*;
use psio::pssz::{BoundedList, BoundedString, Nested};

/// The service's own account.
const PRODUCERS: AccountNumber = account!("producers");
/// The joint account of the producers in force.
const STRONG: AccountNumber = account!("producers+3");
const TRANSACT: AccountNumber = account!("transact");
const ROOT: AccountNumber = account!("root");
const AUTH_DELEGATE: AccountNumber = account!("auth-delg");
const AUTH_NONE: AccountNumber = account!("auth-none");

/// The producer a tester chain is booted with: an open account (whoever
/// sends as it is taken at its word) with no block key.
const A: AccountNumber = PRODUCER_ACCOUNT;
const B: AccountNumber = account!("bob");
const C: AccountNumber = account!("carol");
const D: AccountNumber = account!("dave");
const E: AccountNumber = account!("erin");
const X: AccountNumber = account!("xavier");
const Y: AccountNumber = account!("yolanda");

/// A decision lives this many seconds.
const LIFETIME: u32 = 604_800;

// What the chain says when it refuses (a part of each text).
const NOT_AUTHORIZED: &str = "runAs: caller is not authorized";
const NOT_A_PRODUCER: &str = "only a producer in force";
// The node's rule, in the node's words, and the node's alone to hold:
// it refuses a service's put of the status row that asks for a change
// while a change an earlier block announced is pending
// (`CHANGE_PENDING`, asked at
// rust/node/psinode-native/src/native_functions.rs:373). The service
// does not write the rule a second time, so no fault planted in the
// service turns a line that expects this text: the rule is held by the
// node's own test
// `a_block_asked_for_producers_and_a_verify_service_announces_the_producers`
// (rust/node/psinode-native/tests/replaced_change.rs), which goes
// red with the node's check taken out. The lines that expect it stay
// here as what the chain does.
const PENDING: &str = "a change of consensus is pending";
const NOT_THE_SENDERS: &str = "Authorization for";

// ---------------------------------------------------------------------
// The service's records, as they lie in its tables.

/// Table 0: a candidate.
#[derive(Debug, Clone, PartialEq, psio::PsszPack, psio::PsszUnpack)]
struct Candidate {
    account: AccountNumber,
    endpoint: String,
    claim: Claim,
    finality: Option<Claim>,
    proven: bool,
}

/// Table 1: the one record of the most producers a set may name.
#[derive(Debug, Clone, PartialEq, psio::PsszPack, psio::PsszUnpack)]
struct Most {
    maxProds: u8,
}

/// Table 3: an open decision. The votes are accounts, each list in the
/// order of the accounts' numbers. `kind` and `subject` are the two
/// parts of the change's key, by which one change is open once.
#[derive(Debug, Clone, PartialEq, psio::PsszPack, psio::PsszUnpack)]
struct Decision {
    id: u32,
    change: Change,
    proposer: AccountNumber,
    proposed: u32,
    expires: u32,
    yes: Vec<AccountNumber>,
    no: Vec<AccountNumber>,
    kind: u8,
    subject: u64,
}

/// Table 5: how a decision ended. Counts, no names.
#[derive(Debug, Clone, PartialEq, psio::PsszPack, psio::PsszUnpack)]
struct Outcome {
    id: u32,
    change: Change,
    outcome: u8,
    yes: u8,
    no: u8,
    block: u32,
    at: u32,
}

/// Table 6: when a producer last took a key of its own.
#[derive(Debug, Clone, PartialEq, psio::PsszPack, psio::PsszUnpack)]
struct OwnKey {
    account: AccountNumber,
    at: u32,
}

/// The time, in seconds, at which `account` last took a key of its own,
/// if the service holds one.
fn last_own_key(chain: &Chain, account: AccountNumber) -> Option<u32> {
    chain
        .kv_get::<OwnKey, _>(DbId::Service, &(PRODUCERS, 6u16, 0u8, account))
        .unwrap()
        .map(|row| {
            assert_eq!(row.account, account);
            row.at
        })
}

fn candidate_row(chain: &Chain, account: AccountNumber) -> Option<Candidate> {
    chain
        .kv_get(DbId::Service, &(PRODUCERS, 0u16, 0u8, account))
        .unwrap()
}

/// The most producers a set may name, if the producers ever decided it.
fn most(chain: &Chain) -> Option<u8> {
    chain
        .kv_get::<Most, _>(DbId::Service, &(PRODUCERS, 1u16, 0u8))
        .unwrap()
        .map(|row| row.maxProds)
}

fn decision_bytes(chain: &Chain, id: u32) -> Option<Vec<u8>> {
    chain.kv_get_bytes(DbId::Service, &psio::to_key(&(PRODUCERS, 3u16, 0u8, id)))
}

fn decision(chain: &Chain, id: u32) -> Option<Decision> {
    decision_bytes(chain, id).map(|row| psio::from_pssz(&row).expect("a decision"))
}

fn outcome_bytes(chain: &Chain, id: u32) -> Option<Vec<u8>> {
    chain.kv_get_bytes(DbId::Service, &psio::to_key(&(PRODUCERS, 5u16, 0u8, id)))
}

fn outcome(chain: &Chain, id: u32) -> Option<Outcome> {
    outcome_bytes(chain, id).map(|row| psio::from_pssz(&row).expect("a result"))
}

/// How decision `id` ended, with the counts of yes and no.
fn ended(chain: &Chain, id: u32) -> Option<(u8, u8, u8)> {
    outcome(chain, id).map(|row| (row.outcome, row.yes, row.no))
}

// ---------------------------------------------------------------------
// The chain.

fn status(chain: &Chain) -> StatusRow {
    chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .unwrap()
}

fn names(consensus: &Consensus) -> Vec<AccountNumber> {
    consensus.data.producers().iter().map(|p| p.name).collect()
}

/// The producers in force.
fn in_force(chain: &Chain) -> Vec<AccountNumber> {
    names(&status(chain).consensus.current)
}

/// The producers of a decided set that has not taken over yet.
fn pending(chain: &Chain) -> Option<Vec<AccountNumber>> {
    status(chain)
        .consensus
        .next
        .map(|next| names(&next.consensus))
}

fn is_bft(consensus: &Consensus) -> bool {
    matches!(consensus.data, ConsensusData::BftConsensus(_))
}

/// The block being built, in which the next transaction runs: its number
/// and its time in seconds.
fn here(chain: &Chain) -> (u32, u32) {
    let status = status(chain);
    (status.current.blockNum, status.current.time.ticks())
}

/// Finishes blocks until no decided set is waiting to take over.
fn settle(chain: &Chain) {
    for _ in 0..20 {
        chain.start_block();
        if status(chain).consensus.next.is_none() {
            return;
        }
    }
    panic!("a decided set did not take over in 20 blocks");
}

fn sorted(accounts: &[AccountNumber]) -> Vec<AccountNumber> {
    let mut accounts = accounts.to_vec();
    accounts.sort_by_key(|account| account.value);
    accounts
}

// ---------------------------------------------------------------------
// What is sent.

/// An action of the service as a sender packs it: the method's name and
/// its arguments in their order.
fn door<Args: psio::pssz::PsszPack<psio::Pssz>>(
    sender: AccountNumber,
    method: &str,
    args: &Args,
) -> Action {
    Action {
        sender,
        service: PRODUCERS,
        method: MethodNumber::from(method),
        rawData: psio::to_pssz(args).into(),
    }
}

/// What came of a transaction of one action that returns nothing.
struct Sent(TransactionTrace);

impl Sent {
    #[track_caller]
    fn get(self) -> Result<(), psibase::Error> {
        self.0.ok()?;
        Ok(())
    }

    /// The chain refused it, and said `text`.
    #[track_caller]
    fn match_error(self, text: &str) -> Result<(), psibase::Error> {
        self.0.match_error(text)?;
        Ok(())
    }
}

/// What came of a `propose`.
struct Proposed(TransactionTrace);

impl Proposed {
    /// The number of the decision.
    #[track_caller]
    fn get(self) -> Result<u32, psibase::Error> {
        let trace = self.0.ok()?;
        // Transact returns what the transaction's actions returned, one
        // entry for each action.
        let top = trace.action_traces.last().expect("the transaction's trace");
        let mut results = psio::from_pssz::<Vec<Vec<u8>>>(&top.raw_retval)?;
        Ok(psio::from_pssz(&results.swap_remove(0))?)
    }

    #[track_caller]
    fn match_error(self, text: &str) -> Result<(), psibase::Error> {
        self.0.match_error(text)?;
        Ok(())
    }
}

/// Sends one action, unsigned, in a block of its own.
fn send(chain: &Chain, action: Action) -> Sent {
    Sent(push_signed(chain, vec![action], &[]))
}

fn registering(account: AccountNumber, endpoint: &str, claim: &Claim, proof: &[u8]) -> Action {
    door(
        account,
        "regCandidate",
        &(endpoint.to_string(), claim.clone(), proof.to_vec()),
    )
}

/// `account` registers, or registers again, with no block key.
fn register(chain: &Chain, account: AccountNumber, endpoint: &str) -> Sent {
    send(
        chain,
        registering(account, endpoint, &Claim::default(), &[]),
    )
}

fn unregister(chain: &Chain, account: AccountNumber) -> Sent {
    send(chain, door(account, "unregCand", &()))
}

fn address(account: AccountNumber) -> String {
    format!("https://{account}.example")
}

/// A new open account, registered as a candidate with no block key.
fn candidate(chain: &Chain, account: AccountNumber) -> Result<(), psibase::Error> {
    chain.new_account(account)?;
    register(chain, account, &address(account)).get()
}

fn proposing(sender: AccountNumber, change: &Change) -> Action {
    door(sender, "propose", &(change.clone(),))
}

fn propose(chain: &Chain, sender: AccountNumber, change: Change) -> Proposed {
    Proposed(push_signed(chain, vec![proposing(sender, &change)], &[]))
}

fn voting(sender: AccountNumber, id: u32, vote: u8) -> Action {
    door(sender, "vote", &(id, vote))
}

fn vote(chain: &Chain, sender: AccountNumber, id: u32, vote: u8) -> Sent {
    send(chain, voting(sender, id, vote))
}

fn withdraw(chain: &Chain, sender: AccountNumber, id: u32) -> Sent {
    send(chain, door(sender, "withdraw", &(id,)))
}

fn set_of(bft: bool, producers: &[AccountNumber]) -> Change {
    Change::Set {
        bft,
        producers: BoundedList(producers.to_vec()),
    }
}

/// Makes the chain's producers `prod` and `others`, in that order, under
/// BFT or else CFT: the others register, the one producer decides the
/// set, and blocks are finished until it is in force. The chain's first
/// block leaves its own set waiting, so that is let take over first.
fn network(chain: &Chain, others: &[AccountNumber], bft: bool) -> Result<(), psibase::Error> {
    settle(chain);
    let mut all = vec![A];
    for account in others {
        candidate(chain, *account)?;
        all.push(*account);
    }
    propose(chain, A, set_of(bft, &all)).get()?;
    settle(chain);
    let now = status(chain).consensus.current;
    assert_eq!(names(&now), all, "the set did not take over");
    assert_eq!(is_bft(&now), bft);
    Ok(())
}

// ---------------------------------------------------------------------
// What is said.

/// One UI event of the service: the block it was emitted in, who is sent
/// it (`None`: anybody; the accounts in the order of their numbers), and
/// what it says.
#[derive(Debug, Clone, PartialEq)]
struct Said {
    block: u32,
    readers: Option<Vec<AccountNumber>>,
    event: ProducersUi,
}

/// The service's UI events of the blocks finished since the last look.
fn said(chain: &Chain) -> Vec<Said> {
    chain
        .take_events()
        .iter()
        .filter(|e| e.service == PRODUCERS && e.kind == 0)
        .map(|e| {
            let event = unpack_event(&e.event).expect("a UI event");
            Said {
                block: e.blockNum,
                readers: event.readers.map(|readers| sorted(&readers)),
                event: ProducersUi::decode(event.r#type, &event.data).expect("a declared event"),
            }
        })
        .collect()
}

fn to(block: u32, readers: &[AccountNumber], event: ProducersUi) -> Said {
    Said {
        block,
        readers: Some(sorted(readers)),
        event,
    }
}

fn to_anybody(block: u32, event: ProducersUi) -> Said {
    Said {
        block,
        readers: None,
        event,
    }
}

/// The registration of a candidate with no block key, as it is said.
fn keyless(account: AccountNumber, endpoint: &str) -> ProducersUi {
    ProducersUi::CandidateSet {
        account,
        endpoint: BoundedString(endpoint.into()),
        // (no key: its claim names no code)
        keyVerifier: [0; 32],
        keyId: sha256(&psio::to_pssz(&Claim::default())).into(),
        proven: false,
        finality: false,
    }
}

/// `Proposed` as it is said of `change`, opened at `at`: the kind's
/// number beside the change, and the change as bytes of its own.
fn proposed(id: u32, change: &Change, proposer: AccountNumber, at: u32) -> ProducersUi {
    ProducersUi::Proposed {
        id,
        kind: change.kind(),
        change: Nested::new(change).unwrap(),
        proposer,
        proposed: at,
        expires: at + LIFETIME,
    }
}

/// `Decided` as it is said of `change`: how it ended and the counts of
/// yes and no, and the block and its time.
fn decided(id: u32, change: &Change, ended: (u8, u8, u8), block: u32, at: u32) -> ProducersUi {
    ProducersUi::Decided {
        id,
        kind: change.kind(),
        change: Nested::new(change).unwrap(),
        outcome: ended.0,
        yes: ended.1,
        no: ended.2,
        block,
        at,
    }
}

/// What a reader unpacks of the change an event carries: the kind's
/// number and, from the event's bytes of it, the change.
fn carried(said: &Said) -> (u8, Change) {
    match &said.event {
        ProducersUi::Proposed { kind, change, .. } | ProducersUi::Decided { kind, change, .. } => {
            (*kind, change.decode().expect("a change"))
        }
        other => panic!("{other:?} carries no change"),
    }
}

// ---------------------------------------------------------------------
// Keys. Public, deterministic test keys; never keys of anything real.

fn key(n: u8) -> SigningKey {
    SigningKey::from_bytes((&[n; 32]).into()).unwrap()
}

fn public(key: &SigningKey) -> Vec<u8> {
    key.verifying_key()
        .to_public_key_der()
        .unwrap()
        .as_bytes()
        .to_vec()
}

fn sign(key: &SigningKey, digest: &[u8]) -> Vec<u8> {
    let signature: Signature = key.sign_prehash(digest).unwrap();
    // The verifiers only accept the low-S form.
    signature
        .normalize_s()
        .unwrap_or(signature)
        .to_bytes()
        .to_vec()
}

/// Pushes `actions` as one transaction signed with `keys` (and carrying
/// their claims): with none, unsigned, with no claim at all. Into the
/// block being built, which stays open: what is pushed next is in the
/// same block.
fn push_in_block(chain: &Chain, actions: Vec<Action>, keys: &[&SigningKey]) -> TransactionTrace {
    let mut tx = Transaction {
        tapos: Default::default(),
        actions,
        claims: keys.iter().map(|k| chain.key_claim(&public(k))).collect(),
    };
    chain.fill_tapos(&mut tx, 2);
    let verifiers: Vec<_> = keys
        .iter()
        .map(|k| verifier_for(&public(k)).unwrap())
        .collect();
    tx.tapos.claimBudget = chain.signature_budget(&verifiers);
    let bytes = psio::to_pssz(&tx);
    // The keys sign for the block the header names (the head), by its
    // whole id.
    let digest = chain.signed_hash(&bytes);
    let proofs = keys.iter().map(|k| sign(k, &digest[..]).into()).collect();
    chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::unchecked(bytes),
        proofs,
        subjectiveData: None,
    })
}

/// `push_in_block`, and the block is finished: every transaction of
/// these tests is in a block of its own unless a test says otherwise.
fn push_signed(chain: &Chain, actions: Vec<Action>, keys: &[&SigningKey]) -> TransactionTrace {
    let trace = push_in_block(chain, actions, keys);
    chain.start_block();
    trace
}

/// Puts `account` on `auth-sig` with the one key `key`: from here on the
/// chain takes a transaction as the account's only with that key's
/// signature.
fn keyed(chain: &Chain, account: AccountNumber, key: &SigningKey) {
    let spec = || auth_sig::KeySpec::of(public(key).into());
    push_signed(
        chain,
        vec![
            auth_sig::Wrapper::pack_from(account).setKeys(spec(), spec()),
            accounts::Wrapper::pack_from(account).setAuthServ(auth_sig::SERVICE),
        ],
        &[],
    )
    .ok()
    .unwrap();
}

// ---------------------------------------------------------------------
// The tests.

/// S1. WHO DECIDES: a producer in force, and nobody else. A stranger's
/// and a candidate's `propose` and `vote` are refused and change nothing;
/// a producer's same vote then carries the decision, so the refusals
/// were of the sender and of nothing else.
///
/// Fault it catches: the check of the sender dropped from `propose` or
/// from `vote` (anybody opens decisions, or a candidate votes itself in).
#[psibase::test_case(packages("Producers"))]
fn only_a_producer_opens_or_votes(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    candidate(&chain, X)?;
    let stranger = account!("stranger");
    chain.new_account(stranger)?;

    propose(&chain, stranger, Change::MaxProducers(20)).match_error(NOT_A_PRODUCER)?;
    propose(&chain, X, Change::Admit(X)).match_error(NOT_A_PRODUCER)?;
    // (the service's own account is not a producer either)
    propose(&chain, PRODUCERS, Change::MaxProducers(20)).match_error(NOT_A_PRODUCER)?;

    let id = propose(&chain, A, Change::MaxProducers(20)).get()?;
    let open = decision(&chain, id).expect("an open decision");
    assert_eq!(open.yes, vec![A]);
    vote(&chain, stranger, id, YES).match_error(NOT_A_PRODUCER)?;
    vote(&chain, X, id, YES).match_error(NOT_A_PRODUCER)?;
    vote(&chain, PRODUCERS, id, YES).match_error(NOT_A_PRODUCER)?;
    assert_eq!(decision(&chain, id), Some(open));
    assert_eq!(most(&chain), None);

    vote(&chain, B, id, YES).get()?;
    assert_eq!(most(&chain), Some(20));
    Ok(())
}

/// S2. ONE PRODUCER DECIDES ALONE, AT ONCE: its proposal is the one yes
/// the change needs, so the change is made in the same transaction. The
/// set it decided is pending from that block, the decision is not kept,
/// its result is, and both events are said. Until the set has taken over
/// a second change of the set cannot be made: the vote that would make
/// it is refused whole and leaves nothing.
///
/// Fault it catches: a number of needed votes that one producer cannot
/// reach (n/2 + 2), or a proposal that does not count its own yes.
#[psibase::test_case(packages("Producers"))]
fn one_producer_decides_at_once(chain: psibase::Chain) -> Result<(), psibase::Error> {
    // The first block's own set takes over before anything is decided.
    settle(&chain);
    candidate(&chain, B)?;
    candidate(&chain, C)?;
    said(&chain);

    let (block, at) = here(&chain);
    let id = propose(&chain, A, Change::Admit(B)).get()?;
    let consensus = status(&chain).consensus;
    assert_eq!(names(&consensus.current), vec![A]);
    let next = consensus.next.expect("the decided set is pending");
    assert_eq!(names(&next.consensus), vec![A, B]);
    assert_eq!(next.blockNum, block);
    assert_eq!(decision(&chain, id), None);
    assert_eq!(
        outcome(&chain, id),
        Some(Outcome {
            id,
            change: Change::Admit(B),
            outcome: APPLIED,
            yes: 1,
            no: 0,
            block,
            at,
        })
    );
    assert_eq!(
        said(&chain),
        vec![
            to(block, &[A, B], proposed(id, &Change::Admit(B), A, at)),
            to_anybody(
                block,
                decided(id, &Change::Admit(B), (APPLIED, 1, 0), block, at)
            ),
        ]
    );

    // The next block: the set is still pending. (The node refuses the
    // set this would ask for: see `PENDING`.)
    propose(&chain, A, Change::Admit(C)).match_error(PENDING)?;
    assert_eq!(decision(&chain, id + 1), None);
    assert_eq!(outcome(&chain, id + 1), None);
    assert_eq!(pending(&chain), Some(vec![A, B]));

    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, B]);
    // Of two, one yes is not enough any more. (And the refused proposal
    // took no number.)
    let second = propose(&chain, A, Change::Admit(C)).get()?;
    assert_eq!(second, id + 1);
    assert_eq!(decision(&chain, second).expect("open").yes, vec![A]);
    assert_eq!(pending(&chain), None);
    Ok(())
}

/// S3. UNDER CFT A MAJORITY CARRIES: of three producers one yes changes
/// nothing and the second makes the change.
///
/// Fault it catches: a majority counted as n/2 (one of three decides).
#[psibase::test_case(packages("Producers"))]
fn a_majority_carries_under_cft(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    candidate(&chain, D)?;

    let id = propose(&chain, A, Change::Admit(D)).get()?;
    assert_eq!(pending(&chain), None);
    assert_eq!(decision(&chain, id).expect("open").yes, vec![A]);
    assert_eq!(outcome(&chain, id), None);

    vote(&chain, B, id, YES).get()?;
    assert_eq!(pending(&chain), Some(vec![A, B, C, D]));
    assert_eq!(decision(&chain, id), None);
    assert_eq!(ended(&chain, id), Some((APPLIED, 2, 0)));
    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, B, C, D]);
    assert!(!is_bft(&status(&chain).consensus.current));
    Ok(())
}

/// S4. UNDER BFT TWO THIRDS AND ONE CARRY: of three producers two yes
/// change nothing and the third makes the change. (Three, not four: of
/// four the two forms need the same three, and a service counting by the
/// wrong form would pass.) The set it decides keeps the form.
///
/// Fault it catches: the CFT rule used under BFT (two of three decide).
#[psibase::test_case(packages("Producers"))]
fn two_thirds_plus_one_carries_under_bft(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], true)?;
    candidate(&chain, D)?;

    let id = propose(&chain, A, Change::Admit(D)).get()?;
    vote(&chain, B, id, YES).get()?;
    assert_eq!(pending(&chain), None);
    assert_eq!(decision(&chain, id).expect("open").yes, sorted(&[A, B]));
    assert_eq!(outcome(&chain, id), None);

    vote(&chain, C, id, YES).get()?;
    let next = status(&chain).consensus.next.expect("the decided set");
    assert_eq!(names(&next.consensus), vec![A, B, C, D]);
    assert!(is_bft(&next.consensus));
    assert_eq!(decision(&chain, id), None);
    assert_eq!(ended(&chain, id), Some((APPLIED, 3, 0)));
    Ok(())
}

/// S5. ONE ACCOUNT, ONE VOTE: a producer that votes yes on its own
/// proposal, or proposes the same change again, has still voted once.
/// The repeat writes nothing (the record is the same bytes), says
/// nothing, and the decision is not carried by it; the yes of a second
/// ACCOUNT carries it, with two counted.
///
/// Fault it catches: a vote appended without looking for the account
/// (one producer carries a decision by repeating itself).
#[psibase::test_case(packages("Producers"))]
fn one_account_one_vote(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    let change = Change::MaxProducers(20);
    let id = propose(&chain, A, change.clone()).get()?;
    let record = decision_bytes(&chain, id).expect("an open decision");
    said(&chain);

    vote(&chain, A, id, YES).get()?;
    assert_eq!(decision_bytes(&chain, id), Some(record.clone()));
    assert_eq!(propose(&chain, A, change).get()?, id);
    assert_eq!(decision_bytes(&chain, id), Some(record));
    assert_eq!(said(&chain), vec![]);
    assert_eq!(most(&chain), None);

    vote(&chain, B, id, YES).get()?;
    assert_eq!(most(&chain), Some(20));
    assert_eq!(ended(&chain, id), Some((APPLIED, 2, 0)));
    Ok(())
}

/// S6. A VOTE IS COUNTED WHILE ITS ACCOUNT IS A PRODUCER IN FORCE, AND
/// NOT AFTER. Of five, A and B say yes to a change (three are needed).
/// The others remove B. Of the four that remain three are needed still:
/// C's yes makes two (A, C), not three, the decision stays open, and B
/// is gone from its record. D's yes is the third.
///
/// A PRODUCER THAT IS REMOVED IS STILL A CANDIDATE: its registration is
/// what it was, so the producers can admit it again as it stands, and
/// it leaves the candidates by its own `unregCand` and no other way.
///
/// Faults it catches: the stored list counted as it stands (a producer
/// that was removed still decides); the registration erased with the
/// seat (an account's own record, taken from it by others' votes).
#[psibase::test_case(packages("Producers"))]
fn a_vote_of_an_account_that_left_does_not_count(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    network(&chain, &[B, C, D, E], false)?;
    let id = propose(&chain, A, Change::MaxProducers(20)).get()?;
    vote(&chain, B, id, YES).get()?;
    assert_eq!(decision(&chain, id).expect("open").yes, sorted(&[A, B]));
    let registration = candidate_row(&chain, B).expect("B's registration");

    let removal = propose(&chain, C, Change::Remove(B)).get()?;
    vote(&chain, D, removal, YES).get()?;
    vote(&chain, E, removal, YES).get()?;
    assert_eq!(ended(&chain, removal), Some((APPLIED, 3, 0)));
    assert_eq!(candidate_row(&chain, B), Some(registration.clone()));
    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, C, D, E]);
    assert_eq!(candidate_row(&chain, B), Some(registration));

    vote(&chain, C, id, YES).get()?;
    assert_eq!(most(&chain), None);
    assert_eq!(
        decision(&chain, id).expect("still open").yes,
        sorted(&[A, C])
    );

    vote(&chain, D, id, YES).get()?;
    assert_eq!(most(&chain), Some(20));
    assert_eq!(ended(&chain, id), Some((APPLIED, 3, 0)));
    Ok(())
}

/// S7. THE NUMBER NEEDED IS THAT OF THE SET IN FORCE WHEN THE VOTE IS
/// COUNTED. A decision opened among three (two needed) has one yes. The
/// set grows to five (three needed): the second yes does not carry it,
/// the third does.
///
/// Fault it catches: the number needed kept from when the decision was
/// opened.
#[psibase::test_case(packages("Producers"))]
fn needed_follows_the_set_in_force(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    candidate(&chain, D)?;
    candidate(&chain, E)?;
    let id = propose(&chain, A, Change::MaxProducers(20)).get()?;

    let growth = propose(&chain, A, set_of(false, &[A, B, C, D, E])).get()?;
    vote(&chain, B, growth, YES).get()?;
    assert_eq!(ended(&chain, growth), Some((APPLIED, 2, 0)));
    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, B, C, D, E]);

    vote(&chain, B, id, YES).get()?;
    assert_eq!(most(&chain), None);
    assert_eq!(
        decision(&chain, id).expect("still open").yes,
        sorted(&[A, B])
    );

    vote(&chain, C, id, YES).get()?;
    assert_eq!(most(&chain), Some(20));
    assert_eq!(ended(&chain, id), Some((APPLIED, 3, 0)));
    Ok(())
}

/// S21. THE VOTE AN ACCOUNT ALREADY HAS IS NOT CAST AGAIN, AND THE
/// DECISION IS COUNTED ALL THE SAME. Of four (three needed) A and B say
/// yes to a change. The others' decision removes D, and no action of the
/// service runs when the set of three (two needed) takes over: the first
/// decision is still open, with the two yes that are now enough. A's yes
/// again, which it already has, says nothing of a vote and decides it:
/// the change is made with two counted, and only its end is said.
///
/// Fault it catches: the vote an account already has returned from
/// before the count (a decision that has the votes it needs stays open
/// until somebody changes a vote, and nobody in force can ask).
#[psibase::test_case(packages("Producers"))]
fn the_same_vote_again_is_counted(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B, C, D], false)?;
    let change = Change::MaxProducers(20);
    let id = propose(&chain, A, change.clone()).get()?;
    vote(&chain, B, id, YES).get()?;
    assert_eq!(most(&chain), None);

    let removal = propose(&chain, A, Change::Remove(D)).get()?;
    vote(&chain, B, removal, YES).get()?;
    vote(&chain, C, removal, YES).get()?;
    assert_eq!(ended(&chain, removal), Some((APPLIED, 3, 0)));
    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, B, C]);
    assert_eq!(
        decision(&chain, id).expect("still open").yes,
        sorted(&[A, B])
    );
    assert_eq!(most(&chain), None);
    said(&chain);

    let (block, at) = here(&chain);
    vote(&chain, A, id, YES).get()?;
    assert_eq!(most(&chain), Some(20));
    assert_eq!(decision(&chain, id), None);
    assert_eq!(ended(&chain, id), Some((APPLIED, 2, 0)));
    assert_eq!(
        said(&chain),
        vec![to_anybody(
            block,
            decided(id, &change, (APPLIED, 2, 0), block, at)
        )]
    );
    Ok(())
}

/// S8. A DECIDED SET CHANGES NOTHING UNTIL IT HAS TAKEN OVER. The set
/// {A, B, C} decides {A, B, D}. In the same block, before anything can
/// have taken over, D's vote on another decision is refused (it is not a
/// producer in force yet) and C's is counted and carries it (it still
/// is). After the take-over it is the other way round.
///
/// Fault it catches: the pending set read where there is one.
#[psibase::test_case(packages("Producers"))]
fn a_pending_set_changes_nothing(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    candidate(&chain, D)?;
    let id = propose(&chain, A, Change::MaxProducers(20)).get()?;
    let replacement = propose(&chain, A, set_of(false, &[A, B, D])).get()?;

    // One block for the three that follow.
    let in_this_block = |action| push_in_block(&chain, vec![action], &[]);
    in_this_block(voting(B, replacement, YES)).ok()?;
    in_this_block(voting(D, id, YES)).match_error(NOT_A_PRODUCER)?;
    in_this_block(voting(C, id, YES)).ok()?;
    chain.start_block();

    assert_eq!(in_force(&chain), vec![A, B, C]);
    assert_eq!(pending(&chain), Some(vec![A, B, D]));
    assert_eq!(ended(&chain, replacement), Some((APPLIED, 2, 0)));
    assert_eq!(ended(&chain, id), Some((APPLIED, 2, 0)));
    assert_eq!(most(&chain), Some(20));

    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, B, D]);
    let later = propose(&chain, A, Change::MaxProducers(21)).get()?;
    vote(&chain, C, later, YES).match_error(NOT_A_PRODUCER)?;
    assert_eq!(most(&chain), Some(20));
    vote(&chain, D, later, YES).get()?;
    assert_eq!(most(&chain), Some(21));
    Ok(())
}

/// S9. ONE OPEN DECISION FOR ONE CHANGE. A second producer that proposes
/// a change that is open is given the open decision's number, and its
/// proposal is its yes there; no second decision is made and no number
/// is used up. Under BFT of three, so that the second yes decides
/// nothing; the third proposal of the same change is the third yes.
///
/// Fault it catches: the lookup of an open decision by its change
/// dropped (the same change is open twice, each with a part of the
/// votes).
#[psibase::test_case(packages("Producers"))]
fn the_same_change_is_one_decision(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], true)?;
    let change = Change::MaxProducers(20);
    let (_, at) = here(&chain);
    let id = propose(&chain, A, change.clone()).get()?;
    // The record: the change, its key in two parts (the kind's number
    // and, for this kind, the value), who opened it, when, and until
    // when.
    assert_eq!(
        decision(&chain, id),
        Some(Decision {
            id,
            change: change.clone(),
            proposer: A,
            proposed: at,
            expires: at + LIFETIME,
            yes: vec![A],
            no: vec![],
            kind: 3,
            subject: 20,
        })
    );

    assert_eq!(propose(&chain, B, change.clone()).get()?, id);
    assert_eq!(decision(&chain, id).expect("open").yes, sorted(&[A, B]));
    assert_eq!(decision(&chain, id + 1), None);
    // Another change is another decision, with the next number.
    assert_eq!(propose(&chain, C, Change::MaxProducers(21)).get()?, id + 1);

    assert_eq!(propose(&chain, C, change).get()?, id);
    assert_eq!(most(&chain), Some(20));
    assert_eq!(ended(&chain, id), Some((APPLIED, 3, 0)));
    Ok(())
}

/// S10. A DECISION THAT CAN NO LONGER CARRY IS CLOSED. Of three (two
/// needed) one no leaves it open: the other two can still carry it. The
/// second no closes it as refused: its record is gone, its result is
/// kept with the counts, it is said, and nothing changed. The same
/// change can be proposed again, as a new decision.
///
/// Fault it catches: the no votes held against the number needed and not
/// against what is left of the set (two no of three do not close it).
#[psibase::test_case(packages("Producers"))]
fn a_decision_that_cannot_carry_is_closed(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    let change = Change::MaxProducers(20);
    let id = propose(&chain, A, change.clone()).get()?;
    vote(&chain, B, id, NO).get()?;
    let open = decision(&chain, id).expect("one no of three leaves it open");
    assert_eq!((open.yes, open.no), (vec![A], vec![B]));
    said(&chain);

    let (block, at) = here(&chain);
    vote(&chain, C, id, NO).get()?;
    assert_eq!(decision(&chain, id), None);
    assert_eq!(
        outcome(&chain, id),
        Some(Outcome {
            id,
            change: change.clone(),
            outcome: REFUSED,
            yes: 1,
            no: 2,
            block,
            at,
        })
    );
    assert_eq!(most(&chain), None);
    assert_eq!(
        said(&chain),
        vec![
            to(
                block,
                &[A, B, C],
                ProducersUi::Voted {
                    id,
                    voter: C,
                    vote: NO,
                }
            ),
            to_anybody(block, decided(id, &change, (REFUSED, 1, 2), block, at)),
        ]
    );

    let again = propose(&chain, A, change).get()?;
    assert_eq!(again, id + 1);
    assert!(decision(&chain, again).is_some());
    Ok(())
}

/// S11. A DECISION IS OPEN FOR SEVEN DAYS AND NOT A SECOND MORE. In the
/// block whose time is its last moment a yes that would have carried it
/// changes nothing: the decision is retired as expired, with the votes
/// it had. Decisions past their time are retired by whatever `propose`
/// or `vote` comes next, the oldest first and two at most in one action;
/// one that is still open is not touched and can still be carried.
///
/// Fault it catches: `vote` not looking at the time (a decision is
/// carried after its life).
#[psibase::test_case(packages("Producers"))]
fn an_expired_decision_is_retired_and_never_counted(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    let (_, opened) = here(&chain);
    let first = propose(&chain, A, Change::MaxProducers(20)).get()?;
    let open = decision(&chain, first).expect("open");
    assert_eq!((open.proposed, open.expires), (opened, opened + LIFETIME));
    let second = propose(&chain, A, Change::MaxProducers(21)).get()?;
    let third = propose(&chain, A, Change::MaxProducers(22)).get()?;
    let fourth = propose(&chain, A, Change::MaxProducers(23)).get()?;
    said(&chain);

    // The block at the first one's last moment: the others, opened a
    // second and more after it, have that much left.
    chain.start_block_at(block_time_from_seconds(i64::from(open.expires)).unwrap());
    let (block, at) = here(&chain);
    assert_eq!(at, open.expires);
    vote(&chain, B, first, YES).get()?;
    assert_eq!(most(&chain), None);
    assert_eq!(decision(&chain, first), None);
    let expired = |id, most, block, at| Outcome {
        id,
        change: Change::MaxProducers(most),
        outcome: EXPIRED,
        yes: 1,
        no: 0,
        block,
        at,
    };
    assert_eq!(outcome(&chain, first), Some(expired(first, 20, block, at)));
    assert_eq!(
        said(&chain),
        vec![to_anybody(
            block,
            decided(first, &Change::MaxProducers(20), (EXPIRED, 1, 0), block, at)
        )]
    );
    for id in [second, third, fourth] {
        assert!(decision(&chain, id).is_some(), "{id} is still open");
    }

    // A week on, all three are past. A proposal retires two of them, the
    // oldest first, and is itself open.
    chain.start_block_after(MicroSeconds::from_ticks(i64::from(LIFETIME) * 1_000_000));
    let (block, at) = here(&chain);
    let fifth = propose(&chain, C, Change::MaxProducers(24)).get()?;
    assert_eq!(
        outcome(&chain, second),
        Some(expired(second, 21, block, at))
    );
    assert_eq!(outcome(&chain, third), Some(expired(third, 22, block, at)));
    assert_eq!(decision(&chain, second), None);
    assert_eq!(decision(&chain, third), None);
    assert!(decision(&chain, fourth).is_some());
    assert_eq!(outcome(&chain, fourth), None);
    assert_eq!(decision(&chain, fifth).expect("open").yes, vec![C]);

    // A yes on the one that is left retires it and counts for nothing.
    let (block, at) = here(&chain);
    vote(&chain, B, fourth, YES).get()?;
    assert_eq!(
        outcome(&chain, fourth),
        Some(expired(fourth, 23, block, at))
    );
    assert_eq!(decision(&chain, fourth), None);
    assert_eq!(most(&chain), None);

    vote(&chain, B, fifth, YES).get()?;
    assert_eq!(most(&chain), Some(24));
    Ok(())
}

/// S12. A CANDIDATE THAT LEAVES TAKES ITS OPEN ADMISSION WITH IT: the
/// decision to admit it is retired as void in the same action, with the
/// votes it had, and both are said.
///
/// Fault it catches: the decision left open (the producers go on voting
/// on an account that is no candidate).
#[psibase::test_case(packages("Producers"))]
fn leaving_voids_the_open_admission(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    candidate(&chain, X)?;
    let id = propose(&chain, A, Change::Admit(X)).get()?;
    assert!(decision(&chain, id).is_some());
    said(&chain);

    let (block, at) = here(&chain);
    unregister(&chain, X).get()?;
    assert_eq!(candidate_row(&chain, X), None);
    assert_eq!(decision(&chain, id), None);
    assert_eq!(
        outcome(&chain, id),
        Some(Outcome {
            id,
            change: Change::Admit(X),
            outcome: VOID,
            yes: 1,
            no: 0,
            block,
            at,
        })
    );
    assert_eq!(
        said(&chain),
        vec![
            to_anybody(block, ProducersUi::CandidateGone { account: X }),
            to_anybody(
                block,
                decided(id, &Change::Admit(X), (VOID, 1, 0), block, at)
            ),
        ]
    );
    assert_eq!(pending(&chain), None);
    Ok(())
}

/// S13. THE DOORS THAT TOOK THE SERVICE'S OWN ACCOUNT AS SENDER ARE GONE.
/// `addProducer`, `removeProducer`, `setConsensus`, `setFinality` and
/// `setMaxProds` are no actions of the service. `setProducers` is the
/// chain's first block's and is refused after it: sent as `producers` on
/// a chain whose one producer is an open account (which stands behind
/// every transaction), sent with that producer's signature once its
/// account answers to a key, and as a staged transaction it proposed and
/// so accepted. Nothing of it changes the set or the maximum.
///
/// Fault it catches: `setProducers` let through while the chain has
/// producers (the producers' account, and so a staged transaction,
/// replaces the set past every decision).
#[psibase::test_case(packages("Producers", "StagedTx"))]
fn the_old_doors_are_gone(chain: psibase::Chain) -> Result<(), psibase::Error> {
    const GONE: &str = "unknown service action";
    const BY_DECISIONS: &str = "the producers are changed by their own decisions";
    settle(&chain);
    candidate(&chain, B)?;
    let seat = |name| Producer {
        name,
        auth: Claim::default(),
        finality: None,
    };
    let both = || vec![seat(A), seat(B)];
    let cft = ConsensusData::CftConsensus(CftConsensus { producers: both() });
    let none: Option<AccountNumber> = None;

    send(&chain, door(PRODUCERS, "addProducer", &(B,))).match_error(GONE)?;
    send(&chain, door(PRODUCERS, "removeProducer", &(A,))).match_error(GONE)?;
    send(&chain, door(PRODUCERS, "setConsensus", &(cft,))).match_error(GONE)?;
    send(&chain, door(PRODUCERS, "setFinality", &(none,))).match_error(GONE)?;
    send(&chain, door(PRODUCERS, "setMaxProds", &(5u8,))).match_error(GONE)?;

    let set = door(PRODUCERS, "setProducers", &(both(),));
    send(&chain, set.clone()).match_error(BY_DECISIONS)?;

    // The producer's account answers to a key from here on: unsigned,
    // the chain does not take the transaction as the producers' at all;
    // signed, it does, and the service refuses it.
    let producers_key = key(3);
    keyed(&chain, A, &producers_key);
    push_signed(&chain, vec![set.clone()], &[]).match_error(NOT_THE_SENDERS)?;
    push_signed(&chain, vec![set.clone()], &[&producers_key]).match_error(BY_DECISIONS)?;
    // Staged by the producer, to run as soon as it is accepted: its
    // proposal is its acceptance, and it is all the producers there are.
    push_signed(
        &chain,
        vec![staged_tx::Wrapper::pack_from(A).propose(vec![set], true)],
        &[&producers_key],
    )
    .match_error(BY_DECISIONS)?;

    assert_eq!(in_force(&chain), vec![A]);
    assert_eq!(pending(&chain), None);
    assert_eq!(most(&chain), None);
    Ok(())
}

/// S14. A BLOCK KEY SIGNS NOTHING OF THE JOINT ACCOUNT. Each of the two
/// producers has a block key in its seat (registered with its proof,
/// taken, in force) and its ACCOUNT answers to another key. A
/// transaction of the producers' joint account that carries the two
/// block keys' signatures is refused: this service asks each producer's
/// account, and never looks at the key of its seat. The same
/// transaction under the two accounts' keys is taken.
///
/// Fault it catches (in this service's `checkAuthSys`): a producer
/// counted as agreeing where the key of its seat is among the claims
/// (whoever holds the nodes' block keys, which sign every block and lie
/// on every producing machine, acts as the producers).
#[psibase::test_case(packages("Producers"))]
fn a_block_key_signs_nothing_of_the_joint_account(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    network(&chain, &[B], false)?;
    let (block_a, block_b) = (key(51), key(52));
    let (account_a, account_b) = (key(53), key(54));
    for (producer, block_key) in [(A, &block_a), (B, &block_b)] {
        register_key(&chain, producer, block_key)?;
        send(&chain, taking(producer)).get()?;
        settle(&chain);
        assert_eq!(key_in_force(&chain, producer), claim_of(&chain, block_key));
    }
    keyed(&chain, A, &account_a);
    keyed(&chain, B, &account_b);
    let was = snapshot_interval(&chain);
    assert_ne!(was, Some(600));

    let joint = || vec![as_the_joint_account(600)];
    push_signed(&chain, joint(), &[&block_a, &block_b]).match_error(NOT_THE_SENDERS)?;
    assert_eq!(snapshot_interval(&chain), was);
    push_signed(&chain, joint(), &[&account_a, &account_b]).ok()?;
    assert_eq!(snapshot_interval(&chain), Some(600));
    Ok(())
}

/// S15. EVERY CHANGE IS SAID ONCE, TO THOSE IT IS FOR, AND NOTHING IS
/// SAID OF AN ACTION THAT CHANGED NOTHING. After each action the events
/// of its block are exactly these: a registration, whole, to anybody; a
/// decision opened and each vote on it, to the producers in force and
/// the candidate it admits; a decision's end, to anybody. The two that
/// carry a change carry its kind's number and the bytes of exactly the
/// change that was proposed. A registration repeated, a vote repeated,
/// a vote never cast taken back, a refused action, and the take-over of
/// a decided set say nothing.
///
/// Fault it catches: `Voted` emitted before the vote is found unchanged
/// (a reader is told of votes that were not cast; in a client that moves
/// a vote it never held).
#[psibase::test_case(packages("Producers"))]
fn every_change_is_said_once(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    chain.new_account(X)?;
    chain.new_account(Y)?;
    said(&chain);

    // A candidate: its registration, whole, each time it changes.
    let (block, _) = here(&chain);
    register(&chain, X, "https://x.example").get()?;
    assert_eq!(
        said(&chain),
        vec![to_anybody(block, keyless(X, "https://x.example"))]
    );
    register(&chain, X, "https://x.example").get()?;
    assert_eq!(said(&chain), vec![]);
    let (block, _) = here(&chain);
    register(&chain, X, "https://x.example:8080").get()?;
    assert_eq!(
        said(&chain),
        vec![to_anybody(block, keyless(X, "https://x.example:8080"))]
    );

    // A decision opens: its proposer's yes is in `Proposed`.
    let (block, at) = here(&chain);
    let id = propose(&chain, A, Change::Admit(X)).get()?;
    let readers = [A, B, C, X];
    let opened = said(&chain);
    assert_eq!(
        opened,
        vec![to(block, &readers, proposed(id, &Change::Admit(X), A, at))]
    );
    // What a reader unpacks of it: the kind's number, and from the
    // event's bytes exactly the change that was proposed.
    assert_eq!(carried(&opened[0]), (0, Change::Admit(X)));

    // Votes: one event for each vote that changed, none for the rest.
    vote(&chain, A, id, YES).get()?;
    assert_eq!(said(&chain), vec![]);
    vote(&chain, B, id, NONE).get()?;
    assert_eq!(said(&chain), vec![]);
    let voted = |vote| ProducersUi::Voted { id, voter: B, vote };
    let (block, _) = here(&chain);
    vote(&chain, B, id, NO).get()?;
    assert_eq!(said(&chain), vec![to(block, &readers, voted(NO))]);
    vote(&chain, B, id, NO).get()?;
    assert_eq!(said(&chain), vec![]);
    let (block, _) = here(&chain);
    vote(&chain, B, id, NONE).get()?;
    assert_eq!(said(&chain), vec![to(block, &readers, voted(NONE))]);

    // The vote that carries it: the vote, then the end.
    let (block, at) = here(&chain);
    vote(&chain, B, id, YES).get()?;
    let carried_it = said(&chain);
    assert_eq!(
        carried_it,
        vec![
            to(block, &readers, voted(YES)),
            to_anybody(
                block,
                decided(id, &Change::Admit(X), (APPLIED, 2, 0), block, at)
            ),
        ]
    );
    assert_eq!(carried(&carried_it[1]), (0, Change::Admit(X)));
    // The take-over is the node's act: no action runs, nothing is said.
    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, B, C, X]);
    assert_eq!(said(&chain), vec![]);

    // Taken back, by its proposer and by nobody else.
    let (block, at) = here(&chain);
    let most_of_20 = Change::MaxProducers(20);
    let taken = propose(&chain, A, most_of_20.clone()).get()?;
    let opened = said(&chain);
    assert_eq!(
        opened,
        vec![to(
            block,
            &[A, B, C, X],
            proposed(taken, &most_of_20, A, at)
        )]
    );
    assert_eq!(carried(&opened[0]), (3, most_of_20.clone()));
    withdraw(&chain, B, taken).match_error("only its proposer")?;
    assert_eq!(said(&chain), vec![]);
    assert!(decision(&chain, taken).is_some());
    let (block, at) = here(&chain);
    withdraw(&chain, A, taken).get()?;
    assert_eq!(decision(&chain, taken), None);
    assert_eq!(ended(&chain, taken), Some((WITHDRAWN, 1, 0)));
    let ended_it = said(&chain);
    assert_eq!(
        ended_it,
        vec![to_anybody(
            block,
            decided(taken, &most_of_20, (WITHDRAWN, 1, 0), block, at)
        )]
    );
    assert_eq!(carried(&ended_it[0]), (3, most_of_20));
    withdraw(&chain, A, taken).match_error("no such decision")?;

    // A candidate leaves: once.
    register(&chain, Y, "https://y.example").get()?;
    said(&chain);
    let (block, _) = here(&chain);
    unregister(&chain, Y).get()?;
    assert_eq!(
        said(&chain),
        vec![to_anybody(block, ProducersUi::CandidateGone { account: Y })]
    );
    unregister(&chain, Y).get()?;
    assert_eq!(said(&chain), vec![]);
    Ok(())
}

/// S16. THE RESULTS KEPT ARE THE LAST 32. One producer decides 32
/// changes: 32 results. The 33rd erases the first and no other. A result
/// is the change, how it ended, the counts of yes and no, and when: its
/// record is exactly that, and holds no account.
///
/// Fault it catches: no result ever erased (state that grows with every
/// decision for as long as the chain lives).
#[psibase::test_case(packages("Producers"))]
fn results_are_the_last_32(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (block, at) = here(&chain);
    let mut ids = Vec::new();
    for n in 0..32u8 {
        ids.push(propose(&chain, A, Change::MaxProducers(20 + n)).get()?);
    }
    for id in &ids {
        assert!(outcome(&chain, *id).is_some(), "the result of {id}");
    }
    assert_eq!(
        outcome_bytes(&chain, ids[0]),
        Some(psio::to_pssz(&Outcome {
            id: ids[0],
            change: Change::MaxProducers(20),
            outcome: APPLIED,
            yes: 1,
            no: 0,
            block,
            at,
        }))
    );

    let last = propose(&chain, A, Change::MaxProducers(60)).get()?;
    assert_eq!(outcome(&chain, ids[0]), None);
    for id in &ids[1..] {
        assert!(outcome(&chain, *id).is_some(), "the result of {id}");
    }
    assert_eq!(ended(&chain, last), Some((APPLIED, 1, 0)));
    assert_eq!(most(&chain), Some(60));
    Ok(())
}

/// S18. THE MOST PRODUCERS A SET MAY NAME IS BOUNDED BOTH WAYS: a number
/// below the producers in force, and one above 128, are refused when
/// proposed; the two ends are taken. And the maximum holds: with three
/// in force and three the most, the yes that would admit a fourth is
/// refused whole (its vote is not recorded), and is taken once the
/// maximum is higher.
///
/// Fault it catches: either bound dropped.
#[psibase::test_case(packages("Producers"))]
fn maximum_producers_is_bounded(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    candidate(&chain, D)?;
    propose(&chain, A, Change::MaxProducers(2))
        .match_error("below the number of producers in force")?;
    propose(&chain, A, Change::MaxProducers(129)).match_error("at most 128")?;
    assert_eq!(most(&chain), None);

    let low = propose(&chain, A, Change::MaxProducers(3)).get()?;
    vote(&chain, B, low, YES).get()?;
    assert_eq!(most(&chain), Some(3));

    let admission = propose(&chain, A, Change::Admit(D)).get()?;
    vote(&chain, B, admission, YES).match_error("Maximum producers (3) exceeded")?;
    assert_eq!(decision(&chain, admission).expect("open").yes, vec![A]);
    assert_eq!(pending(&chain), None);

    let high = propose(&chain, A, Change::MaxProducers(128)).get()?;
    vote(&chain, B, high, YES).get()?;
    assert_eq!(most(&chain), Some(128));
    vote(&chain, B, admission, YES).get()?;
    assert_eq!(pending(&chain), Some(vec![A, B, C, D]));
    Ok(())
}

/// THE OPEN DECISIONS ARE 32 AT MOST. Among three producers one yes
/// decides nothing, so each of 32 changes proposed stays open. The 33rd
/// is refused and uses up no number; a vote on one that is open is
/// still taken; once one of the 32 is taken back the 33rd is opened,
/// and the next is refused again.
///
/// Fault it catches: the number of open decisions not looked at (the
/// service's state grows by a record for every proposal).
#[psibase::test_case(packages("Producers"))]
fn at_most_32_decisions_are_open(chain: psibase::Chain) -> Result<(), psibase::Error> {
    const FULL: &str = "32 decisions are open";
    network(&chain, &[B, C], false)?;
    let mut ids = Vec::new();
    for n in 0..32u8 {
        ids.push(propose(&chain, A, Change::MaxProducers(20 + n)).get()?);
    }
    propose(&chain, A, Change::MaxProducers(60)).match_error(FULL)?;
    vote(&chain, B, ids[31], NO).get()?;
    assert_eq!(decision(&chain, ids[31]).expect("open").no, vec![B]);

    withdraw(&chain, A, ids[7]).get()?;
    assert_eq!(
        propose(&chain, A, Change::MaxProducers(60)).get()?,
        ids[31] + 1
    );
    propose(&chain, A, Change::MaxProducers(61)).match_error(FULL)?;
    Ok(())
}

/// WHAT CANNOT BE DECIDED IS REFUSED WHEN IT IS PROPOSED, with the
/// reason, and opens nothing: to remove the last producer there is, to
/// admit a producer or an account that is no candidate, to remove an
/// account that is no producer, a set of nobody, one that names an
/// account twice or one that is no candidate, and the snapshot interval
/// (its route through `root` is not built yet). A vote is yes, no or
/// none, and on a decision there is. A node address is 256 bytes at
/// most.
///
/// And a decision whose change stopped being possible while it was open
/// ends as void when its votes are next counted: here the account it
/// would admit became a producer by a decision of the whole set.
///
/// Faults it catches: a set that names an account twice taken (the node
/// is given two seats of one name); a vote of any number recorded; an
/// address of any length stored and said; an open decision counted
/// without asking again whether its change can still be made.
#[psibase::test_case(packages("Producers"))]
fn what_cannot_be_decided_is_refused(chain: psibase::Chain) -> Result<(), psibase::Error> {
    settle(&chain);
    propose(&chain, A, Change::Remove(A)).match_error("The last producer cannot be removed")?;

    network(&chain, &[B, C], false)?;
    candidate(&chain, D)?;
    chain.new_account(X)?;
    propose(&chain, A, Change::Admit(B)).match_error("bob is already a producer")?;
    propose(&chain, A, Change::Admit(X)).match_error("xavier is not a registered candidate")?;
    propose(&chain, A, Change::Remove(D)).match_error("dave is not a producer")?;
    propose(&chain, A, set_of(false, &[])).match_error("There must be at least one producer")?;
    propose(&chain, A, set_of(false, &[A, D, D])).match_error("dave is named twice")?;
    propose(&chain, A, set_of(false, &[A, X]))
        .match_error("xavier is not a registered candidate")?;

    let long = "a".repeat(257);
    register(&chain, X, &long).match_error("the node address is at most 256 bytes")?;
    assert_eq!(candidate_row(&chain, X), None);
    register(&chain, X, &long[..256]).get()?;
    assert_eq!(
        candidate_row(&chain, X).expect("a candidate").endpoint,
        long[..256].to_string()
    );

    // Nothing was opened and no number was used: the set the three were
    // made by was decision 1.
    let id = propose(&chain, A, Change::Admit(D)).get()?;
    assert_eq!(id, 2);
    vote(&chain, B, id, 3).match_error("a vote is 0 (none), 1 (yes) or 2 (no)")?;
    vote(&chain, B, id + 1, YES).match_error("no such decision")?;
    assert_eq!(decision(&chain, id).expect("open").yes, vec![A]);

    // D becomes a producer another way.
    let whole = propose(&chain, B, set_of(false, &[A, B, C, D])).get()?;
    vote(&chain, C, whole, YES).get()?;
    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, B, C, D]);
    // The decision to admit it is still open. The next vote on it finds
    // that there is nothing left to decide.
    assert!(decision(&chain, id).is_some());
    vote(&chain, B, id, YES).get()?;
    assert_eq!(decision(&chain, id), None);
    assert_eq!(ended(&chain, id), Some((VOID, 2, 0)));
    assert_eq!(pending(&chain), None);
    Ok(())
}

/// The claim of a block key: the code that checks its kind, by the hash
/// of that code as `chain` holds it (the code of the key type's checker
/// account), and the key.
fn claim_of(chain: &Chain, key: &SigningKey) -> Claim {
    chain.key_claim(&public(key))
}

/// `account` registers the block key `key`, with the proof that it holds
/// it.
fn register_key(
    chain: &Chain,
    account: AccountNumber,
    key: &SigningKey,
) -> Result<(), psibase::Error> {
    let claim = claim_of(chain, key);
    let proof = sign(key, &candidate_key_digest(account, &claim)[..]);
    send(
        chain,
        registering(account, &address(account), &claim, &proof),
    )
    .get()
}

fn taking(account: AccountNumber) -> Action {
    door(account, "takeKey", &())
}

/// The key of `account`'s seat in a set.
fn key_in(consensus: &Consensus, account: AccountNumber) -> Claim {
    let seats = consensus.data.producers();
    let seat = seats.iter().find(|seat| seat.name == account);
    seat.expect("a seat").auth.clone()
}

fn key_in_force(chain: &Chain, account: AccountNumber) -> Claim {
    key_in(&status(chain).consensus.current, account)
}

/// `KeyTaken` as it is said, to anybody, of `account` taking `key` in
/// `block`.
fn taken(chain: &Chain, block: u32, account: AccountNumber, key: &SigningKey) -> Said {
    let claim = claim_of(chain, key);
    to_anybody(
        block,
        ProducersUi::KeyTaken {
            account,
            // (the code of the key, as its claim names it)
            keyVerifier: claim.verifier.into(),
            keyId: sha256(&psio::to_pssz(&claim)).into(),
            block,
        },
    )
}

/// S19. A PRODUCER TAKES ITS OWN NEW KEY, ALONE, AND ONCE A DAY. A
/// producer in force that has registered another key, with the proof that
/// it holds it, takes it with `takeKey`: nobody votes, the set that is
/// decided has that key in its seat and is the set in force in all
/// else, and it is said to anybody. Refused, and nothing changed: by an
/// account that is no producer in force (a stranger; a candidate with a
/// proven key); with a registration that has no proven key, or that is
/// the key in force; while a change of the producers is pending; and
/// within a day of the last key the producer took, to the second. A day
/// after, it is taken. The day is each producer's own, and a producer's
/// first key waits for none. The time it last took one is kept with its
/// registration and goes with it.
///
/// As the approved mock of the producers' pages draws it
/// (gofractally/psibase#2484: a producer changes its own block key
/// alone, at most once a day).
///
/// Faults it catches: the check of the day dropped (one producer, alone,
/// keeps the chain in a change of consensus, and nothing else can be
/// decided meanwhile); the time kept when the registration is gone (a
/// record of an account that is no candidate, for as long as the chain
/// lives).
#[psibase::test_case(packages("Producers"))]
fn own_key_alone_once_a_day(chain: psibase::Chain) -> Result<(), psibase::Error> {
    const DAY: u32 = 86_400;
    const NOT_IN_FORCE: &str = "only a producer in force takes a key of its own";
    const NO_PROVEN_KEY: &str = "has registered no key with its proof";
    const IN_FORCE_ALREADY: &str = "is the key in force";
    const ONCE_A_DAY: &str = "takes a key of its own at most once a day";

    let register_key = |account, key: &SigningKey| register_key(&chain, account, key);
    let take = |account: AccountNumber| send(&chain, taking(account));
    let key_in_force = |account: AccountNumber| key_in_force(&chain, account);

    network(&chain, &[B], false)?;
    chain.new_account(X)?;
    chain.new_account(C)?;
    let (first, second, candidates, others) = (key(11), key(12), key(13), key(14));
    // (a candidate with a proven key that is no producer; and the other
    // producer, ready to take a key of its own)
    register_key(C, &candidates)?;
    register_key(A, &others)?;
    said(&chain);

    // WHO: a producer in force, and nobody else.
    take(X).match_error(NOT_IN_FORCE)?;
    take(C).match_error(NOT_IN_FORCE)?;
    // WHAT: a key it registered with its proof. B's registration has none.
    take(B).match_error(NO_PROVEN_KEY)?;
    assert_eq!(pending(&chain), None);
    assert_eq!(last_own_key(&chain, B), None);
    assert_eq!(said(&chain), vec![]);

    // B registers a key with its proof and takes it: alone.
    register_key(B, &first)?;
    said(&chain);
    let (block, at) = here(&chain);
    take(B).get()?;
    let next = status(&chain).consensus.next.expect("the set with B's key");
    assert_eq!(next.blockNum, block);
    assert_eq!(names(&next.consensus), vec![A, B]);
    assert!(!is_bft(&next.consensus));
    assert_eq!(key_in(&next.consensus, A), Claim::default());
    assert_eq!(key_in(&next.consensus, B), claim_of(&chain, &first));
    // (nothing in force has changed yet)
    assert_eq!(key_in_force(B), Claim::default());
    assert_eq!(last_own_key(&chain, B), Some(at));
    assert_eq!(said(&chain), vec![taken(&chain, block, B, &first)]);

    // WHILE A CHANGE IS PENDING nobody takes a key: A, which never took
    // one and has one to take. (The node refuses the set this would ask
    // for: see `PENDING`.)
    assert!(pending(&chain).is_some());
    take(A).match_error(PENDING)?;
    settle(&chain);
    assert_eq!(key_in_force(B), claim_of(&chain, &first));
    assert_eq!(key_in_force(A), Claim::default());

    // The key in force is not taken again.
    take(B).match_error(IN_FORCE_ALREADY)?;

    // ONCE A DAY: B registers another key at once, and may not take it
    // until a day after it took the first, to the second.
    register_key(B, &second)?;
    take(B).match_error(ONCE_A_DAY)?;
    chain.start_block_at(block_time_from_seconds(i64::from(at + DAY - 1)).unwrap());
    push_in_block(&chain, vec![taking(B)], &[]).match_error(ONCE_A_DAY)?;
    chain.start_block_at(block_time_from_seconds(i64::from(at + DAY)).unwrap());
    assert_eq!(pending(&chain), None);
    assert_eq!(key_in_force(B), claim_of(&chain, &first));
    assert_eq!(last_own_key(&chain, B), Some(at));
    said(&chain);

    let (block, now) = here(&chain);
    assert_eq!(now, at + DAY);
    take(B).get()?;
    let next = status(&chain).consensus.next.expect("the set with B's key");
    assert_eq!(key_in(&next.consensus, B), claim_of(&chain, &second));
    assert_eq!(last_own_key(&chain, B), Some(now));
    assert_eq!(said(&chain), vec![taken(&chain, block, B, &second)]);
    settle(&chain);
    assert_eq!(key_in_force(B), claim_of(&chain, &second));

    // THE DAY IS EACH PRODUCER'S OWN: A takes its first key the same day.
    take(A).get()?;
    settle(&chain);
    assert_eq!(key_in_force(A), claim_of(&chain, &others));
    assert_eq!(key_in_force(B), claim_of(&chain, &second));

    // THE TIME GOES WITH THE REGISTRATION. B is removed by the two of
    // them and is a candidate still, with the time it last took a key;
    // when it leaves the candidates, that is gone too.
    let removal = propose(&chain, A, Change::Remove(B)).get()?;
    vote(&chain, B, removal, YES).get()?;
    settle(&chain);
    assert_eq!(in_force(&chain), vec![A]);
    assert_eq!(last_own_key(&chain, B), Some(now));
    unregister(&chain, B).get()?;
    assert_eq!(last_own_key(&chain, B), None);
    assert!(last_own_key(&chain, A).is_some());
    Ok(())
}

/// S22. A KEY TAKEN AND A SET DECIDED IN ONE BLOCK ARE BOTH KEPT, in
/// either order. A change made in a block starts from the change that
/// block already made, so neither undoes the other.
///
/// The key first: B takes the key it registered and, in the same block,
/// gives the yes that decides a set of three. The decided set has B's
/// seat with the key B took, as the service has said (`KeyTaken`) and
/// recorded (the time of it).
///
/// The set first: B's yes decides a set of four and, in the same block, A
/// takes the key it registered. The decided set is the four, with A's
/// new key.
///
/// Faults it catches: a decided set that takes every producer's seat
/// from the set in force (the key taken in that block is lost, and the
/// producer is held to a day before it can take it again); a key taken
/// into the set in force when the block has decided another (the decided
/// set is gone, and its decision has ended as made).
#[psibase::test_case(packages("Producers"))]
fn a_key_taken_and_a_set_decided_in_one_block(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let in_block = |action: Action| Sent(push_in_block(&chain, vec![action], &[])).get();

    network(&chain, &[B], false)?;
    candidate(&chain, C)?;
    candidate(&chain, D)?;
    let (of_a, of_b) = (key(21), key(22));
    register_key(&chain, A, &of_a)?;
    register_key(&chain, B, &of_b)?;
    // (Each that joins has a key of its own: beside a seat that has a
    // key, a registration with none is no seat. S37, S41.)
    let (of_c, of_d) = (key(23), key(24));
    register_key(&chain, C, &of_c)?;
    register_key(&chain, D, &of_d)?;

    // THE KEY FIRST. A opens the set of three: one yes of the two needed.
    let three = propose(&chain, A, set_of(false, &[A, B, C])).get()?;
    assert_eq!(pending(&chain), None);
    said(&chain);
    let (block, at) = here(&chain);
    in_block(taking(B))?;
    in_block(voting(B, three, YES))?;
    assert_eq!(ended(&chain, three), Some((APPLIED, 2, 0)));
    let next = status(&chain).consensus.next.expect("the set of three");
    assert_eq!(next.blockNum, block);
    assert_eq!(names(&next.consensus), vec![A, B, C]);
    assert_eq!(
        key_in(&next.consensus, B),
        claim_of(&chain, &of_b),
        "the set decided after B took its key has lost that key"
    );
    assert_eq!(key_in(&next.consensus, A), Claim::default());
    assert_eq!(key_in(&next.consensus, C), claim_of(&chain, &of_c));
    assert_eq!(last_own_key(&chain, B), Some(at));
    settle(&chain);
    assert!(said(&chain).contains(&taken(&chain, block, B, &of_b)));
    assert_eq!(in_force(&chain), vec![A, B, C]);
    assert_eq!(key_in_force(&chain, B), claim_of(&chain, &of_b));

    // THE SET FIRST. A opens the set of four: one yes of the two needed
    // of three.
    let four = propose(&chain, A, set_of(false, &[A, B, C, D])).get()?;
    assert_eq!(pending(&chain), None);
    let (block, at) = here(&chain);
    in_block(voting(B, four, YES))?;
    in_block(taking(A))?;
    assert_eq!(ended(&chain, four), Some((APPLIED, 2, 0)));
    let next = status(&chain).consensus.next.expect("the set of four");
    assert_eq!(next.blockNum, block);
    assert_eq!(
        names(&next.consensus),
        vec![A, B, C, D],
        "the key A took has undone the set decided before it"
    );
    assert_eq!(key_in(&next.consensus, A), claim_of(&chain, &of_a));
    assert_eq!(key_in(&next.consensus, B), claim_of(&chain, &of_b));
    assert_eq!(key_in(&next.consensus, D), claim_of(&chain, &of_d));
    assert_eq!(last_own_key(&chain, A), Some(at));
    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, B, C, D]);
    assert_eq!(key_in_force(&chain, A), claim_of(&chain, &of_a));
    assert_eq!(key_in_force(&chain, B), claim_of(&chain, &of_b));
    Ok(())
}

/// S23. THE TESTER'S HELPER CHANGES THE SET AS THE PRODUCERS DO.
/// `Chain::set_producers` is what a test of another service calls to get
/// the producers it needs: the names that are no candidates register,
/// the first producer in force proposes the set, the others vote until
/// it is decided, and blocks are finished until it is in force. Held
/// here on three sets in a row: one producer deciding alone, three
/// deciding under BFT (all three are needed), and two under CFT.
///
/// Fault it catches (in the helper): the others do not vote. A set that
/// one producer cannot decide alone is then never in force.
#[psibase::test_case(packages("Producers"))]
fn the_testers_helper_sets_the_producers(chain: psibase::Chain) -> Result<(), psibase::Error> {
    chain.new_account(B)?;
    chain.new_account(C)?;
    // (the chain's first block leaves its own set waiting: the helper
    // lets it take over)
    chain.set_producers(&[A, B, C], true)?;
    let now = status(&chain).consensus;
    assert_eq!(names(&now.current), vec![A, B, C]);
    assert!(is_bft(&now.current));
    assert_eq!(now.next, None);
    // The two that came in registered, with no key.
    for account in [B, C] {
        let row = candidate_row(&chain, account).expect("a registration");
        assert_eq!((row.claim, row.proven), (Claim::default(), false));
    }
    assert_eq!(candidate_row(&chain, A), None);

    // Three of three are needed under BFT: A proposes, B and C vote.
    chain.set_producers(&[C, B], false)?;
    let now = status(&chain).consensus;
    assert_eq!(names(&now.current), vec![C, B]);
    assert!(!is_bft(&now.current));
    assert_eq!(now.next, None);

    // Two of two under CFT, and the first producer in force is C now.
    chain.set_producers(&[B], false)?;
    assert_eq!(in_force(&chain), vec![B]);
    assert_eq!(pending(&chain), None);

    // A set that cannot be decided is the service's refusal, and the
    // helper's error.
    let refused = chain.set_producers(&[], false).unwrap_err();
    assert!(
        refused.to_string().contains("at least one producer"),
        "{refused}"
    );
    assert_eq!(in_force(&chain), vec![B]);
    Ok(())
}

/// S20. THE CHAIN'S FIRST BLOCK STILL SETS THE PRODUCERS. A tester chain
/// is booted by `create_boot_transactions`, whose first block ends with
/// `setProducers` sent by the service's own account: the producer it
/// names is in force, under CFT. The set that action made is still
/// waiting when a test begins; a few blocks on it has taken over, the
/// same one producer is in force and nothing is pending.
///
/// Fault it catches: `setProducers` refused always (no chain can be
/// started).
#[psibase::test_case(packages("Producers"))]
fn the_first_block_still_sets_the_producers(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let consensus = status(&chain).consensus;
    assert_eq!(names(&consensus.current), vec![A]);
    assert!(!is_bft(&consensus.current));

    settle(&chain);
    assert_eq!(pending(&chain), None);
    let consensus = status(&chain).consensus;
    assert_eq!(names(&consensus.current), vec![A]);
    assert!(!is_bft(&consensus.current));
    Ok(())
}

// ---------------------------------------------------------------------
// The route through `root` (the snapshot interval is decided by it).

/// Transact's record of the snapshots: its table 6, one record.
#[derive(Debug, psio::PsszPack, psio::PsszUnpack)]
struct SnapshotInfo {
    lastSnapshot: BlockTime,
    snapshotInterval: Seconds,
}

/// The snapshot interval Transact holds, in seconds (0: no snapshots,
/// which is what a boot leaves); `None`: no record.
fn snapshot_interval(chain: &Chain) -> Option<i64> {
    chain
        .kv_get::<SnapshotInfo, _>(DbId::Service, &(TRANSACT, 6u16, 0u8))
        .unwrap()
        .map(|row| row.snapshotInterval.ticks())
}

fn auth_service_of(chain: &Chain, account: AccountNumber) -> AccountNumber {
    accounts::Wrapper::push(chain)
        .getAccount(account)
        .get()
        .unwrap()
        .unwrap_or_else(|| panic!("{account} is not an account"))
        .authService
}

fn owner_of(chain: &Chain, account: AccountNumber) -> Option<AccountNumber> {
    auth_delegate::Wrapper::push(chain)
        .getOwner(account)
        .get()
        .unwrap()
}

/// `transact::setSnapTime(seconds)` as Transact itself, asked for by the
/// joint account of the producers.
fn as_the_joint_account(seconds: u32) -> Action {
    transact::Wrapper::pack_from(STRONG).runAs(
        transact::Wrapper::pack_from(TRANSACT).setSnapTime(seconds),
        vec![],
    )
}

/// THE ROUTE BY WHICH THE PRODUCERS CHANGE WHAT `root` OWNS
/// (gofractally/psibase#2484): this service's account asks Transact to
/// run, as the joint account `producers+3`, a second `runAs` that runs
/// Transact's own `setSnapTime` as `transact`. The first is not asked
/// about (this service is the joint account's base and its auth service);
/// the second holds because the joint account stands behind `transact`
/// through `root`. The outer action is sent here as `producers`, which is
/// the sender Transact sees when the service itself makes the call.
///
/// It can fail three ways, and each is held: one `runAs` alone is
/// refused (this service's account does not stand behind `transact`);
/// with `transact` owned by an account nobody stands behind the same two
/// are refused; and the interval is read before and after.
#[psibase::test_case(packages("Producers"))]
fn producers_reach_a_root_owned_account_by_two_run_as(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    // What the route rests on, as the chain's boot left it.
    assert_eq!(auth_service_of(&chain, TRANSACT), AUTH_DELEGATE);
    assert_eq!(owner_of(&chain, TRANSACT), Some(ROOT));
    assert_eq!(auth_service_of(&chain, ROOT), AUTH_DELEGATE);
    assert_eq!(owner_of(&chain, ROOT), Some(STRONG));
    assert_eq!(auth_service_of(&chain, STRONG), PRODUCERS);
    // (This service's own account is one of those `root` owns: what the
    // producers decide for a system account's code, they decide for
    // this app's too.)
    assert_eq!(auth_service_of(&chain, PRODUCERS), AUTH_DELEGATE);
    assert_eq!(owner_of(&chain, PRODUCERS), Some(ROOT));
    assert_eq!(snapshot_interval(&chain), Some(0));

    // One `runAs`, as `transact` at once: this service's account is not
    // behind `transact`. (So authority is checked on this chain, and the
    // two below are not passing unasked.)
    transact::Wrapper::push_from(&chain, PRODUCERS)
        .runAs(
            transact::Wrapper::pack_from(TRANSACT).setSnapTime(3_600),
            vec![],
        )
        .match_error(NOT_AUTHORIZED)?;
    assert_eq!(snapshot_interval(&chain), Some(0));

    // The two, one inside the other.
    transact::Wrapper::push_from(&chain, PRODUCERS)
        .runAs(as_the_joint_account(3_600), vec![])
        .get()?;
    assert_eq!(snapshot_interval(&chain), Some(3_600));

    // `transact` leaves `root`: its owner is an account nobody stands
    // behind. The same two are refused by Transact, and nothing changes.
    let nobody = account!("nobodys");
    accounts::Wrapper::push(&chain)
        .newAccount(nobody, AUTH_NONE, NewAccountMode::RequireNew)
        .get()?;
    auth_delegate::Wrapper::push_from(&chain, TRANSACT)
        .setOwner(nobody)
        .get()?;
    assert_eq!(owner_of(&chain, TRANSACT), Some(nobody));
    transact::Wrapper::push_from(&chain, PRODUCERS)
        .runAs(as_the_joint_account(7_200), vec![])
        .match_error(NOT_AUTHORIZED)?;
    assert_eq!(snapshot_interval(&chain), Some(3_600));
    Ok(())
}

/// S24. THE SNAPSHOT INTERVAL IS DECIDED, by the route S18 holds: the
/// vote that carries `SnapshotInterval(seconds)` has this service ask
/// Transact to run, as the joint account, a second `runAs` that runs
/// Transact's `setSnapTime` as `transact`. Until that vote nothing of
/// Transact's has changed; with it the interval is the one decided, in
/// that transaction, and the decision is a result like any other.
///
/// Where the road is closed (`transact` no longer under `root`) the
/// vote that would decide is refused whole, in Transact's words: the
/// interval is what it was and the decision is open with the votes it
/// had.
///
/// Fault it catches: the change recorded as made and nothing asked of
/// Transact (the result says "applied" and the interval is what it was).
#[psibase::test_case(packages("Producers"))]
fn the_snapshot_interval_is_decided(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    assert_eq!(snapshot_interval(&chain), Some(0));

    let id = propose(&chain, A, Change::SnapshotInterval(3_600)).get()?;
    assert_eq!(snapshot_interval(&chain), Some(0));
    assert_eq!(decision(&chain, id).map(|open| open.yes), Some(vec![A]));
    vote(&chain, B, id, YES).get()?;
    assert_eq!(snapshot_interval(&chain), Some(3_600));
    assert_eq!(decision(&chain, id), None);
    assert_eq!(ended(&chain, id), Some((APPLIED, 2, 0)));
    // (no change of the producers is asked for by it)
    assert_eq!(pending(&chain), None);

    // The road closed: `transact` is owned by an account nobody stands
    // behind.
    let nobody = account!("nobodys");
    accounts::Wrapper::push(&chain)
        .newAccount(nobody, AUTH_NONE, NewAccountMode::RequireNew)
        .get()?;
    auth_delegate::Wrapper::push_from(&chain, TRANSACT)
        .setOwner(nobody)
        .get()?;
    let id = propose(&chain, A, Change::SnapshotInterval(7_200)).get()?;
    vote(&chain, B, id, YES).match_error(NOT_AUTHORIZED)?;
    assert_eq!(snapshot_interval(&chain), Some(3_600));
    assert_eq!(decision(&chain, id).map(|open| open.yes), Some(vec![A]));
    assert_eq!(ended(&chain, id), None);
    Ok(())
}

// ---------------------------------------------------------------------
// The chain's limits (plan 18.4).

/// The chain's row of limits, as the node reads it: what a chain that
/// never wrote one has is the default.
fn limits(chain: &Chain) -> ConfigRow {
    chain
        .kv_get::<ConfigRow, _>(ConfigRow::DB, &config_key())
        .unwrap()
        .unwrap_or_default()
}

/// S25. A LIMIT IS DECIDED, WITHIN ITS FLOOR AND ITS CEILING. Four of the
/// chain's limits are each a kind of change: the most bytes of a block,
/// how deep services call, how many services a transaction calls, how
/// many UI events a block emits. The vote that carries one has Transact
/// set it, by the route S18 holds, and nothing else of the row changes;
/// until that vote the row is what it was.
///
/// Each has a floor and a ceiling IN THIS SERVICE, both allowed: a value
/// outside them is refused when it is proposed, in this service's
/// words, so no decision is ever open that would stop the chain. The
/// ceiling of the UI events moves with the history events the row
/// allows (the node takes the two together up to 2^20): a decision that
/// was within it when opened and is not when its votes are counted ends
/// as void, and the row is what it was.
///
/// Fault it catches: the floor not looked at (a decision is opened, and
/// can be carried, for a block of 1024 bytes: no transaction that would
/// raise it again fits).
#[psibase::test_case(packages("Producers"))]
fn a_limit_is_decided_within_its_floor_and_ceiling(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    let mut expected = limits(&chain);
    assert_eq!(expected, ConfigRow::default());

    // Each is decided, and is then the row's.
    let block = Change::MaxBlockSize(1 << 20);
    let depth = Change::MaxCallDepth(12);
    let services = Change::MaxServices(48);
    let events = Change::MaxUiEvents(4_096);
    for change in [block, depth, services, events] {
        let id = propose(&chain, A, change.clone()).get()?;
        assert_eq!(limits(&chain), expected, "{change:?} before its vote");
        vote(&chain, B, id, YES).get()?;
        match change {
            Change::MaxBlockSize(bytes) => expected.maxBlockSize = bytes,
            Change::MaxCallDepth(depth) => expected.maxCallDepth = Some(depth),
            Change::MaxServices(count) => expected.maxServicesPerTransaction = Some(count),
            Change::MaxUiEvents(count) => expected.maxUiEvents = count,
            _ => unreachable!(),
        }
        assert_eq!(limits(&chain), expected, "{change:?} decided");
        assert_eq!(ended(&chain, id), Some((APPLIED, 2, 0)));
    }

    // The floors and the ceilings: one outside is refused when proposed.
    let history = expected.maxHistoryEvents;
    let ui_ceiling = (1 << 20) - history;
    let bounds: [(fn(u32) -> Change, u32, u32, &str); 4] = [
        (
            Change::MaxBlockSize,
            65_536,
            8 << 20,
            "the most bytes of a block",
        ),
        (Change::MaxCallDepth, 8, 14, "the call depth"),
        (
            Change::MaxServices,
            16,
            64,
            "the most services of a transaction",
        ),
        (
            Change::MaxUiEvents,
            1_024,
            ui_ceiling,
            "the most UI events of a block",
        ),
    ];
    for (kind, floor, ceiling, what) in bounds {
        propose(&chain, A, kind(floor - 1)).match_error(&format!("{what} is at least {floor}"))?;
        propose(&chain, A, kind(ceiling + 1))
            .match_error(&format!("{what} is at most {ceiling}"))?;
    }
    // (and the ends themselves are proposed)
    for (kind, floor, ceiling, _) in bounds {
        propose(&chain, A, kind(floor)).get()?;
        propose(&chain, A, kind(ceiling)).get()?;
    }
    assert_eq!(limits(&chain), expected);

    // The ceiling of the UI events moves: the decision for the ceiling
    // is open with one yes (proposed again, it is that decision), and
    // the row is given one more history event.
    let id = propose(&chain, A, Change::MaxUiEvents(ui_ceiling)).get()?;
    assert_eq!(decision(&chain, id).map(|open| open.yes), Some(vec![A]));
    transact::Wrapper::push_from(&chain, PRODUCERS)
        .runAs(
            transact::Wrapper::pack_from(STRONG).runAs(
                transact::Wrapper::pack_from(TRANSACT).setMaxHistoryEvents(history + 1),
                vec![],
            ),
            vec![],
        )
        .get()?;
    expected.maxHistoryEvents = history + 1;
    assert_eq!(limits(&chain), expected);
    vote(&chain, B, id, YES).get()?;
    assert_eq!(ended(&chain, id), Some((VOID, 2, 0)));
    assert_eq!(limits(&chain), expected);
    Ok(())
}

// ---------------------------------------------------------------------
// Freezing an account (plan 18.5).

const ACCOUNTS: AccountNumber = account!("accounts");

/// Whether the accounts service holds `account`: the bit of its row
/// (the accounts service's table 1), read as it is stored.
fn held(chain: &Chain, account: AccountNumber) -> bool {
    let row = chain
        .kv_get::<accounts::Account, _>(DbId::Service, &(ACCOUNTS, 1u16, 0u8, account))
        .unwrap()
        .unwrap_or_else(|| panic!("{account} is not an account"));
    row.state & accounts::HELD != 0
}

/// What a transaction sent as a held account is refused with.
fn held_words(account: AccountNumber) -> String {
    format!("{account} is held: nothing can be done as it until the hold is released")
}

/// Table 8: an account a decision of the producers froze. The account,
/// and nothing else: the hold itself is the accounts service's, in the
/// account's row (`held`).
#[derive(Debug, Clone, PartialEq, psio::PsszPack, psio::PsszUnpack)]
struct Taken {
    account: AccountNumber,
}

/// Whether this service has a record that a decision froze `account`.
/// The record's bytes are read as they are stored, and are the account
/// alone.
fn recorded_frozen(chain: &Chain, account: AccountNumber) -> bool {
    let key = psio::to_key(&(PRODUCERS, 8u16, 0u8, account));
    match chain.kv_get_bytes(DbId::Service, &key) {
        None => false,
        Some(row) => {
            assert_eq!(
                row,
                psio::to_pssz(&Taken { account }),
                "the record of {account} is the account and nothing else"
            );
            true
        }
    }
}

/// S26. AN ACCOUNT IS FROZEN AND UNFROZEN BY DECISION. The vote that
/// carries `Freeze(account)` has the accounts service freeze it, asked
/// as that service by the route S18 holds: the account's transactions
/// are refused from then on, and were taken until that vote. `Unfreeze`
/// has it release the account. The account's auth service is what it
/// was throughout.
///
/// `Unfreeze` PUTS BACK WHAT A DECISION TOOK, and nothing else: this
/// service keeps its own record of the account (the account alone: the
/// hold is the accounts service's to keep),
/// written by the `Freeze` that is made and gone with the `Unfreeze`
/// that is made. An account nobody can act as for another
/// reason (it was made so) has no such record: to unfreeze it is
/// refused, and to freeze it is refused in the words that are true of
/// it.
///
/// Refused when proposed, in this service's words: an account that is
/// none; one that is frozen already, and for `Unfreeze` one no decision
/// froze; a producer in force or in a set that is decided and waiting
/// (its vote is counted: it is removed first); and the accounts the
/// road back runs through (`root`, the producers' joint account, this
/// service's and the accounts service's): a decision that froze one of
/// them could not be undone by any other.
///
/// Faults it catches: a producer in force frozen (the rest need a vote
/// nobody can cast until it is removed); the accounts service's own
/// account frozen (no decision unfreezes anything after it); an
/// `Unfreeze` taken for an account no decision froze (it is carried,
/// recorded as made, and the account is what it was).
#[psibase::test_case(packages("Producers"))]
fn an_account_is_frozen_and_unfrozen_by_decision(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    assert_eq!(owner_of(&chain, ACCOUNTS), Some(ROOT));
    chain.new_account(X)?;
    chain.new_account(Y)?;
    let was = auth_service_of(&chain, X);
    assert_ne!(was, AUTH_NONE);
    assert!(!held(&chain, X));
    assert!(!recorded_frozen(&chain, X));

    // Nothing until the vote that carries it: X's transactions are taken.
    let id = propose(&chain, A, Change::Freeze(X)).get()?;
    register(&chain, X, "x.example").get()?;
    assert!(!held(&chain, X));
    assert!(!recorded_frozen(&chain, X));
    vote(&chain, B, id, YES).get()?;
    assert_eq!(ended(&chain, id), Some((APPLIED, 2, 0)));
    assert!(held(&chain, X));
    assert!(recorded_frozen(&chain, X));
    assert_eq!(auth_service_of(&chain, X), was);
    unregister(&chain, X).match_error(&held_words(X))?;
    assert!(candidate_row(&chain, X).is_some());
    // (and nobody else's are touched)
    assert!(!held(&chain, Y));
    register(&chain, Y, "y.example").get()?;

    // What is refused when proposed.
    let refused = |change: Change, why: &str| propose(&chain, A, change).match_error(why);
    const NO_DECISION_FROZE: &str = "was not frozen by a decision of the producers";
    refused(Change::Freeze(X), "xavier is frozen already")?;
    refused(Change::Unfreeze(Y), &format!("yolanda {NO_DECISION_FROZE}"))?;
    let nobody = account!("nobodys");
    refused(Change::Freeze(nobody), "nobodys is not an account")?;
    refused(
        Change::Unfreeze(nobody),
        &format!("nobodys {NO_DECISION_FROZE}"),
    )?;
    // An account MADE so that nobody can act as it: no decision froze
    // it, so none unfreezes it, and none freezes what is so already.
    let made = account!("madeso");
    accounts::Wrapper::push(&chain)
        .newAccount(made, AUTH_NONE, NewAccountMode::RequireNew)
        .get()?;
    assert_eq!(auth_service_of(&chain, made), AUTH_NONE);
    refused(
        Change::Unfreeze(made),
        &format!("madeso {NO_DECISION_FROZE}"),
    )?;
    refused(Change::Freeze(made), "nobody can act as madeso already")?;
    assert!(!recorded_frozen(&chain, made));
    refused(Change::Freeze(B), "bob is a producer: it is removed first")?;
    for road in [ROOT, STRONG, PRODUCERS, ACCOUNTS] {
        refused(
            Change::Freeze(road),
            &format!("{road} is not frozen by a decision"),
        )?;
    }
    // A producer of a set that is decided and waiting: D is admitted,
    // and in that same block nobody opens a decision to freeze it.
    candidate(&chain, D)?;
    let admit = propose(&chain, A, Change::Admit(D)).get()?;
    let in_this_block = |action| push_in_block(&chain, vec![action], &[]);
    in_this_block(voting(B, admit, YES)).ok()?;
    in_this_block(proposing(A, &Change::Freeze(D)))
        .match_error("dave is a producer: it is removed first")?;
    chain.start_block();
    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, B, C, D]);

    // And back: its transactions again, under the auth service it had
    // all along. (Four producers under CFT: three carry.)
    let id = propose(&chain, A, Change::Unfreeze(X)).get()?;
    vote(&chain, B, id, YES).get()?;
    assert!(held(&chain, X));
    assert!(recorded_frozen(&chain, X));
    vote(&chain, C, id, YES).get()?;
    assert_eq!(ended(&chain, id), Some((APPLIED, 3, 0)));
    assert!(!held(&chain, X));
    assert!(!recorded_frozen(&chain, X));
    assert_eq!(auth_service_of(&chain, X), was);
    unregister(&chain, X).get()?;
    assert_eq!(candidate_row(&chain, X), None);
    // (unfrozen, it is not unfrozen again)
    refused(Change::Unfreeze(X), &format!("xavier {NO_DECISION_FROZE}"))?;
    Ok(())
}

/// S30. NO ACCOUNT NOBODY CAN ACT AS BECOMES A PRODUCER. Its seat would
/// be a vote nobody can give: the account sends nothing, and when the
/// producers act jointly the service that decides for it answers no. (It
/// would stop nothing: the answer is a no and not an abort. What stops every
/// joint act is an account whose auth service aborts when it is asked,
/// gofractally/psibase#3450, which this rule does not see.) So a
/// candidate whose account is frozen, or that nobody can act as for any
/// other reason, is not admitted: alone or in a set, refused when it is
/// proposed, in this service's words. An admission that was open when
/// its candidate was frozen has nothing to decide: the vote that would
/// have carried it ends it as void, and the set is what it was.
/// Unfrozen, the candidate is admitted as any other.
///
/// (The other half is S26's: a producer in force, or one of a set that
/// is decided and waiting, is not frozen.)
///
/// Fault it catches: the account not asked about (the admission of a
/// frozen candidate is carried, and the set to come has a producer
/// nobody can act as).
#[psibase::test_case(packages("Producers"))]
fn an_account_nobody_can_act_as_is_not_admitted(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    const NOBODY_CAN: &str = "nobody can act as xavier";
    network(&chain, &[B, C], false)?;
    candidate(&chain, X)?;
    candidate(&chain, Y)?;

    // An admission of X is open, with one yes, when X is frozen.
    let admit = propose(&chain, A, Change::Admit(X)).get()?;
    let freeze = propose(&chain, A, Change::Freeze(X)).get()?;
    vote(&chain, B, freeze, YES).get()?;
    assert!(held(&chain, X));
    assert!(decision(&chain, admit).is_some());
    // The yes that would have carried it.
    vote(&chain, B, admit, YES).get()?;
    assert_eq!(ended(&chain, admit), Some((VOID, 2, 0)));
    assert_eq!(decision(&chain, admit), None);
    assert_eq!(pending(&chain), None);

    // Proposed again, alone and in a set: refused, and nothing is open.
    propose(&chain, A, Change::Admit(X)).match_error(NOBODY_CAN)?;
    propose(&chain, A, set_of(false, &[A, B, C, X])).match_error(NOBODY_CAN)?;
    propose(&chain, A, set_of(false, &[A, B, Y, X])).match_error(NOBODY_CAN)?;
    assert_eq!(pending(&chain), None);
    // (the refusal is of X: the other candidate is admitted)
    let other = propose(&chain, A, Change::Admit(Y)).get()?;
    vote(&chain, B, other, YES).get()?;
    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, B, C, Y]);

    // Unfrozen, X is admitted. (Four producers under CFT: three carry.)
    let unfreeze = propose(&chain, A, Change::Unfreeze(X)).get()?;
    vote(&chain, B, unfreeze, YES).get()?;
    vote(&chain, C, unfreeze, YES).get()?;
    assert!(!held(&chain, X));
    let admit = propose(&chain, A, Change::Admit(X)).get()?;
    vote(&chain, B, admit, YES).get()?;
    vote(&chain, C, admit, YES).get()?;
    assert_eq!(ended(&chain, admit), Some((APPLIED, 3, 0)));
    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, B, C, Y, X]);
    Ok(())
}

// ---------------------------------------------------------------------
// What an account says of its node (plan 18.6).

/// Table 7: what an account says of its node.
#[derive(Debug, Clone, PartialEq, psio::PsszPack, psio::PsszUnpack)]
struct CardRow {
    account: AccountNumber,
    card: Card,
}

fn card_of(chain: &Chain, account: AccountNumber) -> Option<Card> {
    chain
        .kv_get::<CardRow, _>(DbId::Service, &(PRODUCERS, 7u16, 0u8, account))
        .unwrap()
        .map(|row| {
            assert_eq!(row.account, account);
            row.card
        })
}

fn set_card(chain: &Chain, account: AccountNumber, card: &Card) -> Sent {
    send(chain, door(account, "setCard", &(card.clone(),)))
}

/// S27. AN ACCOUNT SAYS WHO RUNS ITS NODE, ALONE (`setCard`): no vote,
/// and nothing checks what it says but its form. The account is one
/// with a registration, a candidate or a producer; the chain's first
/// producer, which never registered, registers first. The card is
/// stored whole under its account and said whole, to anybody, each
/// time it changes; the same card again writes and says nothing.
///
/// A card ends two ways, each said once: its account sets the card
/// that says nothing, or takes its registration back. Nothing else
/// erases it: a producer that is removed keeps its registration, and
/// its card.
///
/// Faults it catches: the card stored under one key for everybody
/// (the second account's card replaces the first's); a card left
/// behind when its registration goes (a row nothing erases any more).
#[psibase::test_case(packages("Producers"))]
fn a_candidate_says_who_runs_its_node(chain: psibase::Chain) -> Result<(), psibase::Error> {
    const NO_REGISTRATION: &str = "only an account that has registered a node says who runs it";
    network(&chain, &[B, C], false)?;
    candidate(&chain, D)?;
    candidate(&chain, E)?;
    chain.new_account(X)?;
    said(&chain);
    let card = |operator: &str, country: &[u8; 2]| Card {
        peer: BoundedString(format!("{operator}.example:9000")),
        operator: BoundedString(operator.into()),
        country: *country,
        site: BoundedString("Frankfurt".into()),
        contact: BoundedString(format!("ops@{operator}.example")),
        software: [0, 30, 1],
    };
    let set = |account, card| ProducersUi::CardSet { account, card };
    let gone = |account| ProducersUi::CardGone { account };

    // Who: an account with a registration.
    set_card(&chain, X, &card("xavier", b"DE")).match_error(NO_REGISTRATION)?;
    set_card(&chain, A, &card("prod", b"DE")).match_error(NO_REGISTRATION)?;
    assert_eq!(card_of(&chain, X), None);
    assert_eq!(card_of(&chain, A), None);
    assert_eq!(said(&chain), vec![]);

    // A candidate's card: stored whole, said once.
    let (block, _) = here(&chain);
    set_card(&chain, D, &card("dave", b"DE")).get()?;
    assert_eq!(card_of(&chain, D), Some(card("dave", b"DE")));
    assert_eq!(
        said(&chain),
        vec![to_anybody(block, set(D, card("dave", b"DE")))]
    );
    set_card(&chain, D, &card("dave", b"DE")).get()?;
    assert_eq!(said(&chain), vec![]);
    // Each account has its own.
    let (block, _) = here(&chain);
    set_card(&chain, E, &card("erin", b"FR")).get()?;
    assert_eq!(card_of(&chain, D), Some(card("dave", b"DE")));
    assert_eq!(card_of(&chain, E), Some(card("erin", b"FR")));
    assert_eq!(
        said(&chain),
        vec![to_anybody(block, set(E, card("erin", b"FR")))]
    );
    // Changed: whole again.
    let (block, _) = here(&chain);
    set_card(&chain, D, &card("dave", b"AT")).get()?;
    assert_eq!(card_of(&chain, D), Some(card("dave", b"AT")));
    assert_eq!(
        said(&chain),
        vec![to_anybody(block, set(D, card("dave", b"AT")))]
    );

    // A producer in force has its registration, and so its card; the
    // chain's first producer once it has registered.
    set_card(&chain, B, &card("bob", b"US")).get()?;
    assert_eq!(card_of(&chain, B), Some(card("bob", b"US")));
    register(&chain, A, "https://prod.example").get()?;
    set_card(&chain, A, &card("prod", b"DE")).get()?;
    assert_eq!(card_of(&chain, A), Some(card("prod", b"DE")));
    said(&chain);

    // Its form: the country, and the lengths.
    set_card(&chain, D, &card("dave", b"at")).match_error("a country is two capital letters")?;
    let mut long = card("dave", b"AT");
    long.operator = BoundedString("x".repeat(65));
    set_card(&chain, D, &long).match_error("BoundedString overflow")?;
    assert_eq!(card_of(&chain, D), Some(card("dave", b"AT")));
    assert_eq!(said(&chain), vec![]);

    // The card that says nothing: the account has none, said once.
    let (block, _) = here(&chain);
    set_card(&chain, E, &Card::default()).get()?;
    assert_eq!(card_of(&chain, E), None);
    assert_eq!(said(&chain), vec![to_anybody(block, gone(E))]);
    set_card(&chain, E, &Card::default()).get()?;
    assert_eq!(card_of(&chain, E), None);
    assert_eq!(said(&chain), vec![]);

    // A card goes with its registration, and nobody else's does.
    let (block, _) = here(&chain);
    unregister(&chain, D).get()?;
    assert_eq!(card_of(&chain, D), None);
    assert_eq!(card_of(&chain, B), Some(card("bob", b"US")));
    assert_eq!(
        said(&chain),
        vec![
            to_anybody(block, gone(D)),
            to_anybody(block, ProducersUi::CandidateGone { account: D }),
        ]
    );
    // (an account with no card: its registration alone)
    let (block, _) = here(&chain);
    unregister(&chain, E).get()?;
    assert_eq!(
        said(&chain),
        vec![to_anybody(block, ProducersUi::CandidateGone { account: E })]
    );

    // A producer that is removed keeps its registration, and its card.
    let id = propose(&chain, A, Change::Remove(B)).get()?;
    vote(&chain, C, id, YES).get()?;
    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, C]);
    assert!(candidate_row(&chain, B).is_some());
    assert_eq!(card_of(&chain, B), Some(card("bob", b"US")));
    Ok(())
}

// ---------------------------------------------------------------------
// A producer whose account's auth service fails every question
// (gofractally/psibase#3450).

const NO_KEY: &str = "sender does not have a public key";

/// What the two tests below run, with `failing` the producer (one of
/// the three in force) whose account's auth service fails every call.
fn with_a_producer_whose_auth_fails(
    chain: &Chain,
    failing: AccountNumber,
) -> Result<(), psibase::Error> {
    network(chain, &[B, C], false)?;
    chain.new_account(X)?;
    // A release of one account `root` owns, published by anybody.
    let wren = account!("wren");
    owned_by_root(chain, wren)?;
    let code = marked(&module_of(chain, PRODUCERS), b"wren 1");
    let tree = app_folder(wren, &[(&service_file(wren), &code)], "<p>wren 1</p>");
    let out = publish(chain, X, "/release-1", &tree);
    let release = release_of(
        &out,
        "1",
        vec![of_account(&out, wren, &[(0, &service_file(wren), &code)])],
    );
    // An account on `auth-sig` with no key record: that service ends
    // every transaction that asks it about this account. (Made while
    // the three producers are open accounts: the accounts service's own
    // account, which sends this, is theirs through `root`.)
    let keyless = account!("keyless");
    accounts::Wrapper::push(chain)
        .newAccount(keyless, auth_sig::SERVICE, NewAccountMode::RequireNew)
        .get()?;
    let good: Vec<AccountNumber> = [A, B, C].into_iter().filter(|p| *p != failing).collect();
    // The two others sign with keys of their accounts.
    let keys = [key(1), key(2)];
    keyed(chain, good[0], &keys[0]);
    keyed(chain, good[1], &keys[1]);
    let both = [&keys[0], &keys[1]];
    let by = |one: usize, action: Action| push_signed(chain, vec![action], &[&keys[one]]);
    let proposed_by =
        |one: usize, change: &Change| Proposed(by(one, proposing(good[one], change))).get();

    // While all three answer, a transaction of the joint account that
    // carries the claims of the two is taken.
    push_signed(chain, vec![as_the_joint_account(600)], &both).ok()?;
    assert_eq!(snapshot_interval(chain), Some(600));

    // From here on the third's auth service fails every call. No account
    // is put on `auth-sig` without a key record by `setAuthServ` (that
    // service is asked first and refuses), but one was MADE so above,
    // and the producer's account is given to it: `auth-delg` asks the
    // owner's auth service, which ends the transaction.
    push_signed(
        chain,
        vec![
            auth_delegate::Wrapper::pack_from(failing).setOwner(keyless),
            accounts::Wrapper::pack_from(failing).setAuthServ(AUTH_DELEGATE),
        ],
        &[],
    )
    .ok()?;
    assert_eq!(in_force(chain), vec![A, B, C]);

    // (1) THE FAULT OF gofractally/psibase#3450, shown by a run: the
    // same transaction of the joint account, with the same two claims,
    // is refused in the failing producer's own words. THIS ASSERTION
    // TURNS WHEN #3450 IS MENDED: the transaction is then taken, and
    // the interval is the one it sets.
    push_signed(chain, vec![as_the_joint_account(1_200)], &both).match_error(NO_KEY)?;
    assert_eq!(snapshot_interval(chain), Some(600));

    // (4) Its own vote is its own transaction, which its own auth
    // service refuses: nothing of the decision changes.
    let open = proposed_by(0, &Change::MaxProducers(21))?;
    send(chain, voting(failing, open, YES)).match_error(NO_KEY)?;
    send(chain, voting(failing, open, NO)).match_error(NO_KEY)?;
    assert_eq!(
        decision(chain, open).map(|open| (open.yes, open.no)),
        Some((vec![good[0]], vec![]))
    );

    // (3) A decision of each road is carried by the two, with the
    // failing producer in force: one the service makes by its own
    // write, and those it makes through `root` (as Transact; as an
    // account of a release, with the file store and SetCode; as the
    // accounts service).
    let named = NamedAs(by(0, naming(good[0], &release))).get()?;
    let roads = [
        Change::MaxProducers(20),
        Change::SnapshotInterval(3_600),
        Change::MaxBlockSize(1 << 20),
        Change::Upgrade { release: named },
        Change::Freeze(X),
    ];
    for change in &roads {
        let id = proposed_by(0, change)?;
        by(1, voting(good[1], id, YES)).ok()?;
        assert_eq!(ended(chain, id), Some((APPLIED, 2, 0)), "{change:?}");
    }
    assert_eq!(most(chain), Some(20));
    assert_eq!(snapshot_interval(chain), Some(3_600));
    assert_eq!(limits(chain).maxBlockSize, 1 << 20);
    assert_eq!(code_of(chain, wren), Some(deployed(&code)));
    assert_eq!(pages_of(chain, wren), Some(out.of(wren)));
    assert!(held(chain, X));
    assert_eq!(in_force(chain), vec![A, B, C]);

    // (2) The two remove it: carried, and the set to come is the two.
    let id = proposed_by(0, &Change::Remove(failing))?;
    by(1, voting(good[1], id, YES)).ok()?;
    assert_eq!(ended(chain, id), Some((APPLIED, 2, 0)));
    assert_eq!(pending(chain), Some(good.clone()));
    settle(chain);
    assert_eq!(in_force(chain), good);
    // (and with it gone the joint account's transaction is taken again)
    push_signed(chain, vec![as_the_joint_account(1_200)], &both).ok()?;
    assert_eq!(snapshot_interval(chain), Some(1_200));
    Ok(())
}

/// S28. ONE PRODUCER WHOSE AUTH SERVICE FAILS CLOSES NO DECISION
/// (gofractally/psibase#3450). The joint account's authority is proven
/// by asking each producer's account, in the order of the list, by a
/// call; a call that fails ends the transaction. So one producer whose
/// account's auth service fails, asked before enough others have said
/// yes, closes every transaction sent as the joint account: (1) holds
/// that fault as it is today.
///
/// The decisions do not go that way, and this holds it for every road
/// a decided change takes: `propose` and `vote` are each producer's
/// own transaction, which only its own auth service answers for (4);
/// the votes are counted against the producers in force; and the
/// change is made by this service's own write or through `root`
/// (`as_owned`), where Transact finds the joint account standing
/// behind the account acted for and asks none of the producers (3).
/// So the two others remove the one that fails (2).
///
/// Here the failing producer is the second of the three: the first is
/// asked and says yes, the second ends the transaction. (As the last
/// of three under CFT it would not be asked: two are enough.)
///
/// Fault it catches: a decided change made by a road that asks the
/// producers' accounts again (the vote that carries it is refused
/// whole in the failing producer's words, and nothing the producers
/// decide can be made while it is in force, its own removal included).
#[psibase::test_case(packages("Producers"))]
fn a_producer_whose_auth_fails_closes_no_decision(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    with_a_producer_whose_auth_fails(&chain, B)
}

/// S28, with the failing producer FIRST in the list: the first one the
/// joint account's check asks.
#[psibase::test_case(packages("Producers"))]
fn the_first_producer_whose_auth_fails_closes_no_decision(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    with_a_producer_whose_auth_fails(&chain, A)
}

/// S29. BYTES AFTER AN ACTION'S ARGUMENTS ARE REFUSED. A `vote` and a
/// `propose` whose packed arguments are followed by 64 bytes that are
/// no part of them are not taken: the service's reader of an action's
/// arguments refuses them, in the library's words, before the action
/// runs, and nothing changes. The same bytes without the 64 are taken.
///
/// One case is no case of it: the names of a `Set` are the last
/// member of the arguments and run to their end, so bytes put after
/// them ARE names (64 bytes: eight more). Such a proposal is read
/// whole, as the set it then names, and is held to what any set is.
///
/// A PIN OF A FACT, asked for by the billing design (which lets a
/// transaction of nothing but these two actions through unbilled, and
/// so needs to know that such an action cannot carry bytes of somebody
/// else's): it was not written red. It fails if the reader ever takes
/// bytes after the arguments.
#[psibase::test_case(packages("Producers"))]
fn bytes_after_an_actions_arguments_are_refused(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    let id = propose(&chain, A, Change::MaxProducers(20)).get()?;
    let with_more = |action: &Action| {
        let mut bytes: Vec<u8> = action.rawData.to_vec();
        bytes.extend_from_slice(&[0x5a; 64]);
        Action {
            rawData: bytes.into(),
            ..action.clone()
        }
    };

    // A vote: its arguments are a record of a fixed size.
    let vote = voting(B, id, YES);
    assert_eq!(vote.rawData.to_vec(), vec![5, 2, 0, 0, 0, 1]);
    send(&chain, with_more(&vote)).match_error(
        "invalid argument encoding for vote: pssz: fixed record has trailing payload",
    )?;
    assert_eq!(decision(&chain, id).map(|open| open.yes), Some(vec![A]));
    assert_eq!(most(&chain), None);

    // A proposal: its arguments hold a change, of a size of its own.
    let another = proposing(B, &Change::MaxProducers(21));
    assert_eq!(another.rawData.to_vec(), vec![2, 0, 2, 0, 3, 21]);
    send(&chain, with_more(&another))
        .match_error("invalid argument encoding for propose: pssz: primitive span mismatch")?;
    // (a set's names run to the end of the arguments: eight more names,
    // of no account)
    let set = proposing(B, &set_of(false, &[A, B, C]));
    send(&chain, with_more(&set)).match_error("is not a registered candidate")?;
    assert_eq!(decision(&chain, id + 1), None);

    // The same without the 64 bytes are taken.
    send(&chain, vote).get()?;
    assert_eq!(most(&chain), Some(20));
    assert_eq!(
        Proposed(push_signed(&chain, vec![another], &[])).get()?,
        id + 1
    );
    Ok(())
}

// ---------------------------------------------------------------------
// A release (plan 18.3, 18.12, 18.13).

/// Table 9: a release that is named, whole, with who named it and when,
/// and the time it is past (`NEVER` while a decision for it is open).
#[derive(Debug, Clone, PartialEq, psio::PsszPack, psio::PsszUnpack)]
struct Named {
    id: [u8; 32],
    release: Release,
    by: AccountNumber,
    named: u32,
    until: u32,
}

const NEVER: u32 = u32::MAX;

fn named(chain: &Chain, id: &[u8; 32]) -> Option<Named> {
    chain
        .kv_get(DbId::Service, &(PRODUCERS, 9u16, 0u8, *id))
        .unwrap()
}

fn naming(sender: AccountNumber, release: &Release) -> Action {
    door(sender, "nameRelease", &(release.clone(),))
}

/// What came of a `nameRelease`.
struct NamedAs(TransactionTrace);

impl NamedAs {
    /// The id the service gave the release.
    #[track_caller]
    fn get(self) -> Result<[u8; 32], psibase::Error> {
        let trace = self.0.ok()?;
        let top = trace.action_traces.last().expect("the transaction's trace");
        let mut results = psio::from_pssz::<Vec<Vec<u8>>>(&top.raw_retval)?;
        Ok(psio::from_pssz(&results.swap_remove(0))?)
    }

    #[track_caller]
    fn match_error(self, text: &str) -> Result<(), psibase::Error> {
        self.0.match_error(text)?;
        Ok(())
    }
}

fn name_release(chain: &Chain, sender: AccountNumber, release: &Release) -> NamedAs {
    NamedAs(push_signed(chain, vec![naming(sender, release)], &[]))
}

/// S31. A RELEASE IS NAMED BEFORE IT IS DECIDED. Anybody publishes a
/// release: a folder in their own files, with one app folder for each
/// account it changes. A producer in force NAMES it (`nameRelease`):
/// says, for each account, the folder it runs and each code file with
/// its hash. The service gives it the id that is the SHA-256 of those
/// bytes and keeps it whole; a decision to upgrade is then for that id.
/// Nothing runs it yet.
///
/// The same bytes named again are the same release: nothing is written
/// or said. At most 8 are named and not decided. A named release goes
/// when the decision for it ends. With none it is PAST ITS TIME a week
/// after it was named: no decision is opened for it, the actions that
/// come after take it out (two at most each, the oldest first, and
/// never one whose decision is open), and whoever names it again gives
/// it a week more.
///
/// Refused, in this service's words: a sender that is no producer; what
/// is no release; an account `root` does not own (no decision reaches
/// it), one that is none, one nobody can act as; a code file for an
/// account that is none (V1 makes no account) or for the producers'
/// joint account; a folder the file store does not have whole; a ninth
/// release. And a proposal to upgrade to a release nobody named.
///
/// Faults it catches: the ninth release taken (a producer fills the
/// service's rows with releases of 16 KiB each); a folder that is not
/// stored named (the producers vote on what cannot be made); a named
/// release taken away under its open decision; a release past its time
/// taken as named when it is named again (it is gone the next moment).
#[psibase::test_case(packages("Producers"))]
fn a_release_is_named_before_it_is_decided(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    chain.new_account(X)?;
    let wren = account!("wren");
    owned_by_root(&chain, wren)?;
    let code = marked(&module_of(&chain, PRODUCERS), b"wren 1");
    let out = publish(
        &chain,
        X,
        "/release-1",
        &app_folder(wren, &[(&service_file(wren), &code)], "<p>wren 1</p>"),
    );
    let of_wren = AccountRelease {
        account: wren,
        folder: out.of(wren),
        code: BoundedList(vec![code_file(0, &service_file(wren), &code)]),
    };
    let release = |label: &str, accounts: Vec<AccountRelease>| Release {
        folder: out.folder,
        label: BoundedString(label.into()),
        node: Some([0, 30, 1]),
        accounts: BoundedList(accounts),
    };
    let labelled = |label: &str| release(label, vec![of_wren.clone()]);
    said(&chain);

    // WHAT IS REFUSED. Who names: a producer in force.
    let refused = |sender, release: &Release, why: &str| {
        let id = release.id();
        name_release(&chain, sender, release).match_error(why)?;
        assert_eq!(named(&chain, &id), None, "{why}");
        Ok::<(), psibase::Error>(())
    };
    refused(
        X,
        &labelled("1"),
        "only a producer in force names a release",
    )?;
    // What is no release (its form is the core's: one case of it here).
    refused(
        A,
        &release("1", vec![]),
        "a release names at least one account",
    )?;
    // An account no decision reaches, one that is none, one nobody can
    // act as.
    let other = |account| AccountRelease {
        account,
        ..of_wren.clone()
    };
    refused(
        A,
        &release("1", vec![other(X)]),
        "xavier is not owned by root",
    )?;
    refused(
        A,
        &release("1", vec![other(account!("nosuch"))]),
        "nosuch is not an account",
    )?;
    let made = account!("madeso");
    accounts::Wrapper::push(&chain)
        .newAccount(made, AUTH_NONE, NewAccountMode::RequireNew)
        .get()?;
    refused(
        A,
        &release("1", vec![other(made)]),
        "nobody can act as madeso",
    )?;
    // A code file for an account that is none, and for the joint account.
    let with_code = |account, file: CodeOf| AccountRelease {
        account,
        folder: out.of(wren),
        code: BoundedList(vec![file]),
    };
    refused(
        A,
        &release(
            "1",
            vec![with_code(wren, code_file(1, &query_file(wren), &code))],
        ),
        "wren+1 is not an account",
    )?;
    refused(
        A,
        &release(
            "1",
            vec![with_code(
                PRODUCERS,
                code_file(3, "server/producers-index2.wasm", &code),
            )],
        ),
        "producers+3 is the producers' joint account: it runs no code",
    )?;
    // A folder the file store does not have whole: an account's, the
    // release's own.
    let mut not_stored = labelled("1");
    not_stored.accounts.0[0].folder = [7; 32];
    refused(
        A,
        &not_stored,
        "the folder named for wren is not one the file store has whole",
    )?;
    let mut not_stored = labelled("1");
    not_stored.folder = [7; 32];
    refused(
        A,
        &not_stored,
        "the release's own folder is not one the file store has whole",
    )?;
    // And no decision is opened for a release nobody named.
    propose(
        &chain,
        A,
        Change::Upgrade {
            release: labelled("1").id(),
        },
    )
    .match_error("no release of this id is named")?;
    assert_eq!(said(&chain), vec![]);

    // NAMED: its id is of its bytes, it is kept whole, and it is said.
    let first = labelled("1");
    let (block, at) = here(&chain);
    let id = name_release(&chain, A, &first).get()?;
    assert_eq!(id, first.id());
    let row = Named {
        id,
        release: first.clone(),
        by: A,
        named: at,
        until: at + LIFETIME,
    };
    assert_eq!(named(&chain, &id), Some(row.clone()));
    let said_named = |block, id, label: &str, by, named| {
        to_anybody(
            block,
            ProducersUi::ReleaseNamed {
                id,
                label: BoundedString(label.into()),
                by,
                named,
            },
        )
    };
    assert_eq!(said(&chain), vec![said_named(block, id, "1", A, at)]);
    // (nothing runs it)
    assert_eq!(code_of(&chain, wren), None);

    // The same bytes again, by another producer: the same release.
    assert_eq!(name_release(&chain, B, &first).get()?, id);
    assert_eq!(named(&chain, &id), Some(row));
    assert_eq!(said(&chain), vec![]);

    // EIGHT AT MOST. (One label more is other bytes: another release.)
    let mut ids = vec![id];
    for label in ["2", "3", "4", "5", "6", "7", "8"] {
        ids.push(name_release(&chain, B, &labelled(label)).get()?);
    }
    refused(
        A,
        &labelled("9"),
        "8 releases are named: one is decided, or its week passes, first",
    )?;
    said(&chain);

    // A decision is opened for the third, a while later, with one yes of
    // three. THAT THE RELEASE IS HELD BY A DECISION IS SAID TO ANYBODY
    // (anybody reads how long a release stays named), with the release
    // and nothing of the decision; the decision itself is said to the
    // producers.
    chain.start_block_after(MicroSeconds::from_ticks(10_000_000));
    let third = Change::Upgrade { release: ids[2] };
    let (block, at) = here(&chain);
    let open = propose(&chain, A, third.clone()).get()?;
    assert_eq!(decision(&chain, open).map(|open| open.yes), Some(vec![A]));
    let until = |id: &[u8; 32]| named(&chain, id).map(|row| row.until);
    assert_eq!(until(&ids[2]), Some(NEVER));
    let held = |block, id| to_anybody(block, ProducersUi::ReleaseHeld { id });
    assert_eq!(
        said(&chain),
        vec![
            to(block, &[A, B, C], proposed(open, &third, A, at)),
            held(block, ids[2]),
        ]
    );
    // Once: a vote that leaves the decision open says the vote, and the
    // release is not said again.
    let (block, _) = here(&chain);
    vote(&chain, C, open, NO).get()?;
    assert_eq!(
        said(&chain),
        vec![to(
            block,
            &[A, B, C],
            ProducersUi::Voted {
                id: open,
                voter: C,
                vote: NO,
            }
        )]
    );
    vote(&chain, C, open, NONE).get()?;
    said(&chain);

    // A WEEK AFTER THE LAST WAS NAMED, the seven with no decision are
    // past their time. No decision is opened for one of them.
    let last = named(&chain, &ids[7]).expect("named");
    assert_eq!(last.until, last.named + LIFETIME);
    chain.start_block_at(block_time_from_seconds(i64::from(last.until)).unwrap());
    propose(&chain, A, Change::Upgrade { release: ids[5] }).match_error(
        "this release was named a week ago and not decided: it is named again first",
    )?;
    assert_eq!(said(&chain), vec![]);
    // The next action takes two out, the oldest first; so the ninth is
    // named.
    let (block, at) = here(&chain);
    let gone = |block, id| to_anybody(block, ProducersUi::ReleaseGone { id });
    let ninth = name_release(&chain, C, &labelled("9")).get()?;
    assert_eq!(
        said(&chain),
        vec![
            gone(block, ids[0]),
            gone(block, ids[1]),
            said_named(block, ninth, "9", C, at)
        ]
    );
    let left =
        |chain: &Chain| -> Vec<bool> { ids.iter().map(|id| named(chain, id).is_some()).collect() };
    assert_eq!(
        left(&chain),
        [false, false, true, true, true, true, true, true]
    );
    // The next: the third has its decision open and stays; the fourth
    // and the fifth go.
    let (block, _) = here(&chain);
    vote(&chain, B, open, NONE).get()?;
    assert_eq!(said(&chain), vec![gone(block, ids[3]), gone(block, ids[4])]);
    assert_eq!(
        left(&chain),
        [false, false, true, false, false, true, true, true]
    );
    assert!(decision(&chain, open).is_some());

    // THE EIGHTH IS NAMED AGAIN, past its time as it is and not yet taken
    // out (the sixth and the seventh are, by this action): it has a week
    // more, from now and by this sender, and that is said. So a decision
    // is opened for it.
    let (block, at) = here(&chain);
    assert_eq!(name_release(&chain, A, &labelled("8")).get()?, ids[7]);
    assert_eq!(
        said(&chain),
        vec![
            gone(block, ids[5]),
            gone(block, ids[6]),
            said_named(block, ids[7], "8", A, at)
        ]
    );
    assert_eq!(
        named(&chain, &ids[7]),
        Some(Named {
            id: ids[7],
            release: labelled("8"),
            by: A,
            named: at,
            until: at + LIFETIME,
        })
    );
    let eighth = Change::Upgrade { release: ids[7] };
    let (block, at) = here(&chain);
    assert_eq!(propose(&chain, B, eighth.clone()).get()?, open + 1);
    assert_eq!(until(&ids[7]), Some(NEVER));
    assert_eq!(
        said(&chain),
        vec![
            to(block, &[A, B, C], proposed(open + 1, &eighth, B, at)),
            held(block, ids[7]),
        ]
    );

    // THE DECISION ENDS, here by its proposer taking it back: the release
    // goes with it. (A withdrawal takes nothing else out.)
    let (block, at) = here(&chain);
    withdraw(&chain, A, open).get()?;
    assert_eq!(
        said(&chain),
        vec![
            to_anybody(block, decided(open, &third, (WITHDRAWN, 1, 0), block, at)),
            gone(block, ids[2]),
        ]
    );
    assert_eq!(
        left(&chain),
        [false, false, false, false, false, false, false, true]
    );
    Ok(())
}

// ---------------------------------------------------------------------
// An upgrade (plan 18.3, 18.12, 18.13).

/// Table 10: what the service last made for an account (the account,
/// its folder and its code, as the release said them), and the folder
/// the account ran before that, which its files still keep.
#[derive(Debug, Clone, PartialEq, psio::PsszPack, psio::PsszUnpack)]
struct Running {
    account: AccountNumber,
    folder: [u8; 32],
    code: BoundedList<CodeOf, 4>,
    before: Option<[u8; 32]>,
}

fn running(chain: &Chain, account: AccountNumber) -> Option<Running> {
    chain
        .kv_get(DbId::Service, &(PRODUCERS, 10u16, 0u8, account))
        .unwrap()
}

/// What an account ran before an upgrade: nothing this service made, or
/// that.
#[derive(Debug, Clone, PartialEq, psio::PsszPack, psio::PsszUnpack)]
struct Before {
    account: AccountNumber,
    was: Option<AccountRelease>,
}

/// Table 11: an upgrade that was made, under the number of its decision:
/// the release (none: a going back) with its label, and what each of its
/// accounts ran before.
#[derive(Debug, Clone, PartialEq, psio::PsszPack, psio::PsszUnpack)]
struct Upgraded {
    result: u32,
    release: Option<[u8; 32]>,
    label: BoundedString<32>,
    before: Vec<Before>,
}

fn upgraded(chain: &Chain, result: u32) -> Option<Upgraded> {
    chain
        .kv_get(DbId::Service, &(PRODUCERS, 11u16, 0u8, result))
        .unwrap()
}

/// What `account`'s own address answers for its front page, as a browser
/// asks: the status and the body.
fn front_page(chain: &Chain, account: AccountNumber) -> (u16, String) {
    let reply = chain
        .http(&HttpRequest {
            host: format!("{account}.psibase.io"),
            method: "GET".into(),
            target: "/".into(),
            contentType: "".into(),
            body: Vec::new().into(),
            headers: Vec::new(),
        })
        .unwrap();
    (
        reply.status,
        String::from_utf8_lossy(&reply.body).into_owned(),
    )
}

/// S32. AN UPGRADE MOVES ITS ACCOUNTS TOGETHER. The vote that decides an
/// upgrade makes, in its own transaction and as each account of the
/// release in turn: the folder a path of the account's own files, the
/// account's consent to exactly the code the release names, the folder
/// deployed (the code set), and its pages published. Before that vote
/// nothing of it runs; after it every account runs what the release
/// names, this service among them (it upgrades itself and goes on
/// deciding). What each account ran before is kept under the decision's
/// number, and the named release goes.
///
/// A CODE FILE THAT IS NOT THE CODE THE RELEASE NAMES is not run: the
/// deciding vote is refused whole (by SetCode, which has the account's
/// consent for the named hash and for no other; and in this service's
/// words where the account runs the folder's code already, so that
/// nothing would have been set), and nothing changed for the accounts
/// before it in the release either. The decision stays open.
///
/// Faults it catches: the second account skipped (the accounts of a
/// release run mixed); a release taken as made whose named code the
/// account does not run; nothing kept of what an account ran before
/// (no way back from the upgrade); the code set and the pages left as
/// they were.
#[psibase::test_case(packages("Producers"))]
fn an_upgrade_moves_its_accounts_together(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    chain.new_account(X)?;
    let wren = account!("wren");
    owned_by_root(&chain, wren)?;
    let query = PRODUCERS.with_subaccount(Subaccount(1));
    let (service0, query0) = (module_of(&chain, PRODUCERS), module_of(&chain, query));
    let ran = (code_of(&chain, PRODUCERS), code_of(&chain, query));
    assert!(ran.0.is_some() && ran.1.is_some());
    let pages = (pages_of(&chain, PRODUCERS), pages_of(&chain, wren));
    assert_eq!(pages.1, None);

    // THE RELEASE, published by anybody: this service with its query
    // service, and wren.
    let (service1, query1) = (marked(&service0, b"service 1"), marked(&query0, b"query 1"));
    let wren1 = marked(&service0, b"wren 1");
    let mut tree = app_folder(
        PRODUCERS,
        &[
            (&service_file(PRODUCERS), &service1),
            (&query_file(PRODUCERS), &query1),
        ],
        "<p>producers 1</p>",
    );
    tree.extend(app_folder(
        wren,
        &[(&service_file(wren), &wren1)],
        "<p>wren 1</p>",
    ));
    let out = publish(&chain, X, "/release-1", &tree);
    let of_producers = of_account(
        &out,
        PRODUCERS,
        &[
            (0, &service_file(PRODUCERS), &service1),
            (1, &query_file(PRODUCERS), &query1),
        ],
    );
    let of_wren = of_account(&out, wren, &[(0, &service_file(wren), &wren1)]);
    let release = release_of(&out, "1", vec![of_producers.clone(), of_wren.clone()]);
    let id = name_release(&chain, A, &release).get()?;
    let change = Change::Upgrade { release: id };
    let open = propose(&chain, A, change.clone()).get()?;

    // ONE YES OF THREE: nothing of it runs.
    let nothing_yet = |when: &str| {
        assert_eq!(
            (code_of(&chain, PRODUCERS), code_of(&chain, query)),
            ran,
            "{when}"
        );
        assert_eq!(code_of(&chain, wren), None, "{when}");
        assert_eq!(
            (pages_of(&chain, PRODUCERS), pages_of(&chain, wren)),
            pages,
            "{when}"
        );
        assert_eq!(
            (running(&chain, PRODUCERS), running(&chain, wren)),
            (None, None),
            "{when}"
        );
        assert_eq!(upgraded(&chain, open), None, "{when}");
    };
    nothing_yet("with one yes");
    assert_ne!(front_page(&chain, wren).1, "<p>wren 1</p>");
    said(&chain);

    // THE DECIDING VOTE: every account runs it.
    let (block, at) = here(&chain);
    vote(&chain, B, open, YES).get()?;
    assert_eq!(
        (code_of(&chain, PRODUCERS), code_of(&chain, query)),
        (Some(deployed(&service1)), Some(deployed(&query1)))
    );
    assert_eq!(code_of(&chain, wren), Some(deployed(&wren1)));
    assert_eq!(
        (pages_of(&chain, PRODUCERS), pages_of(&chain, wren)),
        (Some(out.of(PRODUCERS)), Some(out.of(wren)))
    );
    assert_eq!(front_page(&chain, wren), (200, "<p>wren 1</p>".into()));
    // What each runs is kept, and what each ran before under the
    // decision's number: nothing this service made.
    let made = |of: &AccountRelease, before| {
        Some(Running {
            account: of.account,
            folder: of.folder,
            code: of.code.clone(),
            before,
        })
    };
    assert_eq!(running(&chain, PRODUCERS), made(&of_producers, None));
    assert_eq!(running(&chain, wren), made(&of_wren, None));
    let before: Vec<Before> = release
        .accounts
        .0
        .iter()
        .map(|of| Before {
            account: of.account,
            was: None,
        })
        .collect();
    assert_eq!(
        upgraded(&chain, open),
        Some(Upgraded {
            result: open,
            release: Some(id),
            label: BoundedString("1".into()),
            before,
        })
    );
    // It is said as any decision is, and the named release goes.
    assert_eq!(ended(&chain, open), Some((APPLIED, 2, 0)));
    assert_eq!(named(&chain, &id), None);
    assert_eq!(
        said(&chain),
        vec![
            to(
                block,
                &[A, B, C],
                ProducersUi::Voted {
                    id: open,
                    voter: B,
                    vote: YES
                }
            ),
            to_anybody(block, decided(open, &change, (APPLIED, 2, 0), block, at)),
            to_anybody(block, ProducersUi::ReleaseGone { id }),
        ]
    );

    // THE SERVICE THAT UPGRADED ITSELF GOES ON DECIDING: the next
    // release is named, proposed and voted on by its new code.
    //
    // A CODE FILE THAT IS NOT THE CODE NAMED. The second release gives
    // both accounts other code, and names for the LAST of them a hash
    // that is not its file's.
    let (service2, wren2) = (
        marked(&service0, b"service 2"),
        marked(&service0, b"wren 2"),
    );
    let mut tree = app_folder(
        PRODUCERS,
        &[
            (&service_file(PRODUCERS), &service2),
            (&query_file(PRODUCERS), &query1),
        ],
        "<p>producers 2</p>",
    );
    tree.extend(app_folder(
        wren,
        &[(&service_file(wren), &wren2)],
        "<p>wren 2</p>",
    ));
    let out2 = publish(&chain, X, "/release-2", &tree);
    let mut wrong = release_of(
        &out2,
        "2",
        vec![
            of_account(
                &out2,
                PRODUCERS,
                &[
                    (0, &service_file(PRODUCERS), &service2),
                    (1, &query_file(PRODUCERS), &query1),
                ],
            ),
            of_account(&out2, wren, &[(0, &service_file(wren), &wren2)]),
        ],
    );
    wrong.accounts.0.last_mut().unwrap().code.0[0].hash = deployed(b"other code");
    let wrong_id = name_release(&chain, A, &wrong).get()?;
    let second = propose(&chain, A, Change::Upgrade { release: wrong_id }).get()?;
    assert_eq!(second, open + 1);
    said(&chain);
    let as_made = |when: &str| {
        assert_eq!(
            (code_of(&chain, PRODUCERS), code_of(&chain, query)),
            (Some(deployed(&service1)), Some(deployed(&query1))),
            "{when}"
        );
        assert_eq!(code_of(&chain, wren), Some(deployed(&wren1)), "{when}");
        assert_eq!(
            (pages_of(&chain, PRODUCERS), pages_of(&chain, wren)),
            (Some(out.of(PRODUCERS)), Some(out.of(wren))),
            "{when}"
        );
        assert_eq!(
            running(&chain, PRODUCERS),
            made(&of_producers, None),
            "{when}"
        );
        assert_eq!(running(&chain, wren), made(&of_wren, None), "{when}");
    };
    vote(&chain, B, second, YES).match_error("the account must have authorised this code")?;
    as_made("after the vote for a hash that is not the file's");
    assert_eq!(upgraded(&chain, second), None);
    assert_eq!(decision(&chain, second).map(|open| open.yes), Some(vec![A]));
    assert!(named(&chain, &wrong_id).is_some());
    assert_eq!(said(&chain), vec![]);

    // The account runs the folder's code already, and the release names
    // another hash for it: nothing would be set, so SetCode is not
    // asked. Refused in this service's words.
    let mut same = release_of(&out, "1 again", vec![of_wren.clone()]);
    same.accounts.0[0].code.0[0].hash = deployed(b"other code");
    let same_id = name_release(&chain, A, &same).get()?;
    let third = propose(&chain, A, Change::Upgrade { release: same_id }).get()?;
    vote(&chain, B, third, YES)
        .match_error("the folder named for wren does not hold the code named for wren")?;
    as_made("after the vote for a hash the account does not run");
    assert_eq!(upgraded(&chain, third), None);
    Ok(())
}

/// The place of a release folder in its account's files.
fn place(folder: &[u8; 32]) -> String {
    let signs = producers_core::fingerprint(folder);
    format!("/r-{}", core::str::from_utf8(&signs).unwrap())
}

/// Whether `account`'s own files have the release folder `folder` at its
/// place: asked of the file store by an action that changes nothing
/// where the folder is there (a deploy of no code file) and is refused
/// where it is not. Sent as the account, which the chain takes from the
/// one producer of these chains through `root`.
fn keeps(chain: &Chain, account: AccountNumber, folder: &[u8; 32]) -> bool {
    let trace = ipfs::Wrapper::push_from(chain, account)
        .deploy(place(folder), vec![], false)
        .trace;
    chain.start_block();
    match trace.error_text() {
        None => true,
        Some(why) => {
            assert!(why.contains("there is no folder"), "{why}");
            false
        }
    }
}

/// One decision of the one producer: proposed, and so made.
fn decide(chain: &Chain, change: Change) -> Result<u32, psibase::Error> {
    let id = propose(chain, A, change).get()?;
    assert_eq!(ended(chain, id), Some((APPLIED, 1, 0)));
    Ok(id)
}

/// S33. GOING BACK RETURNS EVERY ACCOUNT OF AN UPGRADE TOGETHER, to what
/// each ran before it, by one decision (`GoBack` of the upgrade's
/// number) and with no upload: an account keeps in its own files the
/// folder it runs and the one it ran before. A going back is itself kept
/// as an upgrade is, so going forward again is one more.
///
/// AN ACCOUNT KEEPS TWO RELEASE FOLDERS AND NO MORE: the upgrade that
/// brings a third takes the oldest out of the account's files, in the
/// same act.
///
/// Refused, with the reason: going back from an upgrade that was an
/// account's first by a decision (it has nothing to go back to, and no
/// account of that upgrade returns alone); to a folder an account no
/// longer keeps; and from an upgrade after which eight more were made.
///
/// THE WAY BACK IS KEPT OF THE LAST EIGHT UPGRADES, counted by the
/// upgrades themselves (a going back is one): the ninth takes the first
/// out, and a decision of another kind takes none out, however many
/// end (S38).
///
/// A LIMIT OF THIS VERSION: where the account's own act took the oldest
/// folder out of its files before, the upgrade that would take it out
/// is refused, in the file store's words, which name the account and
/// the path. The repair is the account's: the same folder at the same
/// path again; then the same proposal is made.
///
/// Faults it catches: one account left upgraded; the oldest folder left
/// in the account's files (they grow by one folder an upgrade, for
/// ever); a going back to a folder the account's files no longer hold;
/// what an upgrade kept never erased (a record an upgrade, for as long
/// as the chain lives), or erased by what is no upgrade; a refusal
/// that names neither the account nor the path (the producers read
/// "nothing is at that path" and cannot tell what to put back).
#[psibase::test_case(packages("Producers"))]
fn going_back_returns_every_account_together(chain: psibase::Chain) -> Result<(), psibase::Error> {
    settle(&chain);
    chain.new_account(X)?;
    let (wren, robin) = (account!("wren"), account!("robin"));
    owned_by_root(&chain, wren)?;
    owned_by_root(&chain, robin)?;
    let module = module_of(&chain, PRODUCERS);

    // Three releases: the first two of both accounts, the third of wren
    // alone.
    let folder_of = |account: AccountNumber, n: u8| {
        let code = marked(&module, format!("{account} {n}").as_bytes());
        let page = format!("<p>{account} {n}</p>");
        (
            app_folder(account, &[(&service_file(account), &code)], &page),
            code,
        )
    };
    let mut releases = Vec::new();
    for (n, accounts) in [
        (1u8, vec![wren, robin]),
        (2, vec![wren, robin]),
        (3, vec![wren]),
    ] {
        let mut tree = Vec::new();
        let mut code = Vec::new();
        for account in &accounts {
            let (files, module) = folder_of(*account, n);
            tree.extend(files);
            code.push((*account, module));
        }
        let out = publish(&chain, X, &format!("/release-{n}"), &tree);
        let says: Vec<AccountRelease> = code
            .iter()
            .map(|(account, module)| {
                of_account(&out, *account, &[(0, &service_file(*account), module)])
            })
            .collect();
        releases.push(release_of(&out, &n.to_string(), says));
    }
    // What release `n` says of `account`, and the code it names for it.
    let says = |n: usize, account: AccountNumber| -> AccountRelease {
        let of = &releases[n - 1].accounts.0;
        of.iter().find(|of| of.account == account).cloned().unwrap()
    };
    let upgrade_to = |n: usize| -> Result<u32, psibase::Error> {
        let id = name_release(&chain, A, &releases[n - 1]).get()?;
        decide(&chain, Change::Upgrade { release: id })
    };
    // What `account` runs: the release it is of, by its code and by its
    // pages, which move together.
    let runs = |account: AccountNumber| -> usize {
        let code = code_of(&chain, account).expect("it runs code");
        let n = (1..=3)
            .find(|n| {
                let of = &releases[n - 1].accounts.0;
                of.iter()
                    .any(|of| of.account == account && of.code.0[0].hash == code)
            })
            .expect("the code of one of the releases");
        assert_eq!(pages_of(&chain, account), Some(says(n, account).folder));
        assert_eq!(
            front_page(&chain, account),
            (200, format!("<p>{account} {n}</p>"))
        );
        n
    };
    let row = |account: AccountNumber, n: usize, before: Option<usize>| {
        let of = says(n, account);
        Some(Running {
            account,
            folder: of.folder,
            code: of.code,
            before: before.map(|n| says(n, account).folder),
        })
    };
    let was = |ns: [Option<usize>; 2]| -> Vec<Before> {
        // (in the order of the accounts' numbers, as a release has them)
        let mut before: Vec<Before> = [wren, robin]
            .into_iter()
            .zip(ns)
            .map(|(account, n)| Before {
                account,
                was: n.map(|n| says(n, account)),
            })
            .collect();
        before.sort_by_key(|before| before.account.value);
        before
    };

    // THE FIRST UPGRADE: there is nothing to go back to.
    let first = upgrade_to(1)?;
    assert_eq!((runs(wren), runs(robin)), (1, 1));
    assert_eq!(
        upgraded(&chain, first).map(|u| u.before),
        Some(was([None, None]))
    );
    propose(&chain, A, Change::GoBack(first)).match_error("has nothing to go back to")?;
    // And from what was no upgrade, there is no going back.
    propose(&chain, A, Change::GoBack(first + 20))
        .match_error("no upgrade of this number is kept")?;

    // THE SECOND: each account keeps both folders.
    let second = upgrade_to(2)?;
    assert_eq!((runs(wren), runs(robin)), (2, 2));
    assert_eq!(running(&chain, wren), row(wren, 2, Some(1)));
    assert_eq!(running(&chain, robin), row(robin, 2, Some(1)));
    assert_eq!(
        upgraded(&chain, second).map(|u| u.before),
        Some(was([Some(1), Some(1)]))
    );
    let kept = |account: AccountNumber| -> [bool; 3] {
        [1usize, 2, 3].map(|n| {
            let of = &releases[n - 1].accounts.0;
            of.iter()
                .find(|of| of.account == account)
                .is_some_and(|of| keeps(&chain, account, &of.folder))
        })
    };
    assert_eq!(kept(wren), [true, true, false]);
    assert_eq!(kept(robin), [true, true, false]);

    // GOING BACK from the second: both run the first again, by one
    // decision. It is kept as an upgrade is: of no release, and what
    // each ran before it is the second.
    said(&chain);
    let (block, at) = here(&chain);
    let back = decide(&chain, Change::GoBack(second))?;
    assert_eq!((runs(wren), runs(robin)), (1, 1));
    assert_eq!(running(&chain, wren), row(wren, 1, Some(2)));
    assert_eq!(running(&chain, robin), row(robin, 1, Some(2)));
    assert_eq!(
        upgraded(&chain, back),
        Some(Upgraded {
            result: back,
            release: None,
            label: BoundedString(String::new()),
            before: was([Some(2), Some(2)]),
        })
    );
    assert_eq!(kept(wren), [true, true, false]);
    let events = said(&chain);
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(
        events[1],
        to_anybody(
            block,
            decided(back, &Change::GoBack(second), (APPLIED, 1, 0), block, at)
        )
    );

    // AND FORWARD AGAIN: one more going back, from that one.
    let forward = decide(&chain, Change::GoBack(back))?;
    assert_eq!((runs(wren), runs(robin)), (2, 2));
    assert_eq!(running(&chain, wren), row(wren, 2, Some(1)));

    // THE OLDEST FOLDER ALREADY GONE: wren itself takes the first out of
    // its files. The upgrade that brings a third would take it out, and
    // is refused: the store says which folder of which account is not
    // there. Nothing of the third runs.
    let oldest = says(1, wren).folder;
    ipfs::Wrapper::push_from(&chain, wren)
        .unpin(place(&oldest))
        .get()?;
    chain.start_block();
    assert_eq!(kept(wren), [false, true, false]);
    let named_third = name_release(&chain, A, &releases[2]).get()?;
    let to_third = Change::Upgrade {
        release: named_third,
    };
    propose(&chain, A, to_third.clone()).match_error(&format!(
        "there is no folder {} in the files of wren",
        place(&oldest)
    ))?;
    assert_eq!((runs(wren), runs(robin)), (2, 2));
    assert_eq!(running(&chain, wren), row(wren, 2, Some(1)));
    assert_eq!(kept(wren), [false, true, false]);
    // THE REPAIR: wren puts the same folder at the same path again (the
    // store still has it: its publisher keeps it), and the same proposal
    // is made.
    ipfs::Wrapper::push_from(&chain, wren)
        .setPath(place(&oldest), files::Cid::node(oldest).to_string())
        .get()?;
    chain.start_block();
    assert_eq!(kept(wren), [true, true, false]);

    // THE THIRD, of wren alone: wren keeps the third and the second, and
    // the first is taken out of its files. Robin's are as they were.
    let third = decide(&chain, to_third)?;
    assert_eq!((runs(wren), runs(robin)), (3, 2));
    assert_eq!(running(&chain, wren), row(wren, 3, Some(2)));
    assert_eq!(kept(wren), [false, true, true]);
    assert_eq!(kept(robin), [true, true, false]);
    assert_eq!(running(&chain, robin), row(robin, 2, Some(1)));

    // So there is no going back from the second any more: wren does not
    // keep the folder it ran before it, and robin does not return alone.
    propose(&chain, A, Change::GoBack(second))
        .match_error("wren no longer keeps the folder it ran before")?;
    assert_eq!((runs(wren), runs(robin)), (3, 2));
    // From the third there is: wren runs the second again.
    let from_third = decide(&chain, Change::GoBack(third))?;
    assert_eq!((runs(wren), runs(robin)), (2, 2));
    assert_eq!(running(&chain, wren), row(wren, 2, Some(3)));
    assert_eq!(kept(wren), [false, true, true]);

    // THE WAY BACK IS KEPT OF THE LAST EIGHT UPGRADES. Six were made so
    // far. Decisions of another kind take none out: 27 more end, the
    // first upgrade's result leaves the 32 that are kept, and what that
    // upgrade kept stays.
    assert_eq!(
        (forward, third, from_third),
        (first + 3, first + 4, first + 5)
    );
    for n in 0..27u8 {
        decide(&chain, Change::MaxProducers(20 + n % 2))?;
    }
    assert_eq!(ended(&chain, first), None);
    assert!(upgraded(&chain, first).is_some());
    // The seventh and the eighth (wren goes to the third again, and
    // back): all eight are kept.
    let seventh = decide(&chain, Change::GoBack(from_third))?;
    let eighth = decide(&chain, Change::GoBack(seventh))?;
    assert_eq!((runs(wren), runs(robin)), (2, 2));
    assert!(upgraded(&chain, first).is_some());
    // The ninth takes the first out, and no other.
    let ninth = decide(&chain, Change::GoBack(eighth))?;
    assert_eq!(upgraded(&chain, first), None);
    assert!(upgraded(&chain, second).is_some());
    assert!(upgraded(&chain, ninth).is_some());
    propose(&chain, A, Change::GoBack(first)).match_error("no upgrade of this number is kept")?;
    Ok(())
}

/// S34. A SERVICE THAT CHECKS SIGNATURES IS NOT GIVEN OTHER CODE WHILE A
/// NEW SET OF PRODUCERS WAITS. SetCode refuses that, whoever asks. The
/// vote that would carry a release that holds such a service is refused
/// meanwhile, in this service's words, which name the waiting set and
/// the service, and before any account of the release is touched. The
/// decision stays OPEN with the votes it had: the refused vote is not
/// counted and the decision does not end. The same vote, sent once the
/// set is in force, carries it. While nothing waits such a service is
/// upgraded as any account is, and the key an account stores from then
/// on is checked by its new code. (A key stored before goes on being
/// checked by the code it was stored with: the chain's rule for claims,
/// which an upgrade does not touch.)
///
/// Faults it catches: the check not made here (the first accounts of
/// the release are made, then SetCode refuses the one that checks
/// signatures: the producers read "Cannot update verify services while
/// a consensus update is pending", with no account named); the check
/// made each time the votes are counted (a set that waits for a few
/// blocks ends the open decision as void, and the release is named and
/// voted on again from nothing).
#[psibase::test_case(packages("Producers"))]
fn a_checker_of_signatures_is_not_upgraded_while_a_set_waits(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    chain.new_account(X)?;
    candidate(&chain, D)?;
    let signer = key(7);
    let verify = verifier_for(&public(&signer)).unwrap();
    let wren = account!("wren");
    owned_by_root(&chain, wren)?;
    let (checker, other) = (module_of(&chain, verify), module_of(&chain, PRODUCERS));
    // A decision of the three producers in force: proposed by one,
    // carried by a second.
    let both_decide = |change: Change| -> Result<u32, psibase::Error> {
        let id = propose(&chain, A, change).get()?;
        vote(&chain, B, id, YES).get()?;
        assert_eq!(ended(&chain, id), Some((APPLIED, 2, 0)));
        Ok(id)
    };

    // Two releases of the service that checks signatures, the second
    // with wren beside it.
    let folder = |account: AccountNumber, mark: &str, module: &[u8]| {
        let code = marked(module, mark.as_bytes());
        let page = format!("<p>{mark}</p>");
        (
            app_folder(account, &[(&service_file(account), &code)], &page),
            code,
        )
    };
    let (tree, verify1) = folder(verify, "verify 1", &checker);
    let out = publish(&chain, X, "/release-1", &tree);
    let first = release_of(
        &out,
        "1",
        vec![of_account(
            &out,
            verify,
            &[(0, &service_file(verify), &verify1)],
        )],
    );
    let (mut tree, verify2) = folder(verify, "verify 2", &checker);
    let (more, wren2) = folder(wren, "wren 2", &other);
    tree.extend(more);
    let out = publish(&chain, X, "/release-2", &tree);
    let second = release_of(
        &out,
        "2",
        vec![
            of_account(&out, verify, &[(0, &service_file(verify), &verify2)]),
            of_account(&out, wren, &[(0, &service_file(wren), &wren2)]),
        ],
    );

    // WHILE NOTHING WAITS it is upgraded, and checks signatures.
    let id = name_release(&chain, A, &first).get()?;
    both_decide(Change::Upgrade { release: id })?;
    assert_eq!(code_of(&chain, verify), Some(deployed(&verify1)));
    // A key is checked by the code its checker's account ran when the
    // key was stored (the chain's rule for claims): an account that
    // stores its key now is held to the code just made.
    let checks = |account: AccountNumber| -> Result<(), psibase::Error> {
        chain.new_account(account)?;
        keyed(&chain, account, &signer);
        let signed = |key: &SigningKey| {
            push_signed(
                &chain,
                vec![registering(account, "y", &Claim::default(), &[])],
                &[key],
            )
        };
        signed(&key(8)).match_error(NOT_THE_SENDERS)?;
        signed(&signer).ok()?;
        Ok(())
    };
    checks(Y)?;

    // The second release is named and its decision opened: one yes of
    // the two it needs.
    let id = name_release(&chain, A, &second).get()?;
    let open = propose(&chain, A, Change::Upgrade { release: id }).get()?;
    let as_opened = decision(&chain, open).expect("open");
    assert_eq!((&as_opened.yes, &as_opened.no), (&vec![A], &vec![]));

    // A SET IS DECIDED AND WAITS. (A set that one producer decides alone
    // does not wait a block on these chains: three are in force here.)
    both_decide(set_of(false, &[A, B, D]))?;
    assert_eq!(pending(&chain), Some(vec![A, B, D]));
    said(&chain);

    // THE VOTE THAT WOULD CARRY THE UPGRADE IS REFUSED, and says why.
    let waiting = format!(
        "a new set of producers is waiting: the upgrade of {verify} is made once it is in force"
    );
    vote(&chain, B, open, YES).match_error(&waiting)?;
    // The decision is open as it was, the vote not counted; nothing of
    // the release runs, and nothing is said.
    assert_eq!(decision(&chain, open), Some(as_opened));
    assert_eq!(ended(&chain, open), None);
    assert!(named(&chain, &id).is_some());
    assert_eq!(code_of(&chain, verify), Some(deployed(&verify1)));
    assert_eq!(code_of(&chain, wren), None);
    assert_eq!(running(&chain, wren), None);
    assert_eq!(pending(&chain), Some(vec![A, B, D]));
    assert_eq!(said(&chain), vec![]);

    // ONCE THE SET IS IN FORCE the same vote carries it: two yes of the
    // three now in force.
    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, B, D]);
    vote(&chain, B, open, YES).get()?;
    assert_eq!(ended(&chain, open), Some((APPLIED, 2, 0)));
    assert_eq!(code_of(&chain, verify), Some(deployed(&verify2)));
    assert_eq!(code_of(&chain, wren), Some(deployed(&wren2)));
    checks(E)?;
    Ok(())
}

// ---------------------------------------------------------------------
// The largest upgrade, with the chain's limits at the floors (plan 18.16).

/// The deepest chain of calls of a transaction, as the services called
/// in their order (the first is the action the node itself starts, so
/// the calls nested in it, which the chain's limit counts, are one
/// fewer), and every service it called, each once.
fn walked(trace: &TransactionTrace) -> (Vec<AccountNumber>, Vec<AccountNumber>) {
    type Found = (Vec<AccountNumber>, Vec<AccountNumber>);
    fn walk(action: &ActionTrace, open: &mut Vec<AccountNumber>, found: &mut Found) {
        open.push(action.action.service);
        if open.len() > found.0.len() {
            found.0 = open.clone();
        }
        if !found.1.contains(&action.action.service) {
            found.1.push(action.action.service);
        }
        for inner in &action.inner_traces {
            if let InnerTraceEnum::ActionTrace(inner) = &inner.inner {
                walk(inner, open, found);
            }
        }
        open.pop();
    }
    let mut found = (Vec::new(), Vec::new());
    for action in &trace.action_traces {
        walk(action, &mut Vec::new(), &mut found);
    }
    found
}

fn listed(accounts: &[AccountNumber]) -> String {
    let names: Vec<String> = accounts.iter().map(|account| account.to_string()).collect();
    names.join(" ")
}

/// The code files of an account whose release names the most: the
/// account's own service, its query service, an index service and its
/// validator, each by the sub-account that runs it.
const MOST_CODE: [(u8, &str); 4] = [(0, ""), (1, "-query"), (2, "-index1"), (255, "-validate")];

/// S35. THE LARGEST UPGRADE IS MADE WITH THE CHAIN'S LIMITS AT THE
/// FLOORS. A release names 32 accounts at most and four code files for
/// each. The limits a decision sets (the bytes of a block, the depth of
/// calls, the services of a transaction, the UI events of a block) have
/// each a floor in this service. With every one of them AT its floor,
/// the release of the most accounts, each with the most code files and
/// with an oldest folder to take out of its files, is named and decided,
/// and every account runs it; so is the going back from it; and each
/// limit is raised again by a decision made there. No value a decision
/// may set leaves the producers unable to decide.
///
/// The floors are read from where the service reads them, and the test
/// prints what the deciding transaction took of each (lines that begin
/// MEASURE), so the floors are numbers that were measured. The other
/// services it calls (the file store, SetCode) say their own UI events
/// of every account they change, and may come to say more: the floor of
/// the UI events is held to twice what the largest upgrade emits.
///
/// Fault it catches: a floor below what the largest upgrade takes (the
/// producers lower a limit as far as the service lets them, and no
/// release of the largest size is made until a limit is raised again).
#[psibase::test_case(packages("Producers"))]
fn the_largest_upgrade_is_made_at_the_floors(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use producers_core::{BLOCK_SIZE, CALL_DEPTH, MIN_UI_EVENTS, SERVICES};
    settle(&chain);
    chain.new_account(X)?;
    // A small service's code, marked anew for each account and release:
    // the limits are of calls, events and the bytes sent, not of code.
    let module = module_of(&chain, AUTH_NONE);
    println!(
        "MEASURE bytes of one code file {}, of the 128 a release sets {}",
        module.len(),
        128 * module.len()
    );

    // 32 accounts `root` owns, each with its three sub-accounts.
    let accounts: Vec<AccountNumber> = (1..=32)
        .map(|n| format!("bird{n:02}").parse().unwrap())
        .collect();
    for account in &accounts {
        chain.new_account(*account)?;
        let mut actions = Vec::new();
        for (sub, _) in &MOST_CODE[1..] {
            let target = account.with_subaccount(Subaccount(*sub));
            actions.extend(preapprove_action(*account, target));
            actions.push(new_account_owned_action(*account, target, *account));
        }
        actions.push(auth_delegate::Wrapper::pack_from(*account).setOwner(ROOT));
        actions.push(accounts::Wrapper::pack_from(*account).setAuthServ(AUTH_DELEGATE));
        push_signed(&chain, actions, &[]).ok()?;
    }

    // Three releases of all of them, each of other code for every one of
    // the 128 accounts whose code it sets.
    let mut releases = Vec::new();
    for n in 1..=3u8 {
        let mut tree = Vec::new();
        let mut code = Vec::new();
        for account in &accounts {
            // (Each named as a project names its files:
            // `server/<project><what it is>.wasm`.)
            let files: Vec<(u8, String, Vec<u8>)> = MOST_CODE
                .iter()
                .map(|(sub, what)| {
                    let mark = format!("{account} {sub} {n}");
                    let name = format!("server/{account}{what}.wasm");
                    (*sub, name, marked(&module, mark.as_bytes()))
                })
                .collect();
            let named: Vec<(&str, &[u8])> = files
                .iter()
                .map(|(_, name, module)| (name.as_str(), module.as_slice()))
                .collect();
            tree.extend(app_folder(
                *account,
                &named,
                &format!("<p>{account} {n}</p>"),
            ));
            code.push((*account, files));
        }
        let out = publish(&chain, X, &format!("/release-{n}"), &tree);
        let says = code
            .iter()
            .map(|(account, files)| {
                let files: Vec<(u8, &str, &[u8])> = files
                    .iter()
                    .map(|(sub, name, module)| (*sub, name.as_str(), module.as_slice()))
                    .collect();
                of_account(&out, *account, &files)
            })
            .collect();
        releases.push(release_of(&out, &n.to_string(), says));
    }
    // Whether every account runs release `n`: its code, all four, and
    // its pages.
    let all_run = |n: usize| -> bool {
        releases[n - 1].accounts.0.iter().all(|of| {
            let code = of.code.0.iter().all(|file| {
                let target = psibase::app_folder::code_account(of.account, file.sub);
                code_of(&chain, target) == Some(file.hash)
            });
            code && pages_of(&chain, of.account) == Some(of.folder)
        })
    };

    // The first two are made while the limits are as a chain has them.
    for n in 1..=2 {
        let id = name_release(&chain, A, &releases[n - 1]).get()?;
        decide(&chain, Change::Upgrade { release: id })?;
        assert!(all_run(n), "release {n}");
    }

    // EVERY LIMIT TO ITS FLOOR, by decisions.
    decide(&chain, Change::MaxUiEvents(MIN_UI_EVENTS))?;
    decide(&chain, Change::MaxServices(SERVICES.0))?;
    decide(&chain, Change::MaxCallDepth(CALL_DEPTH.0))?;
    decide(&chain, Change::MaxBlockSize(BLOCK_SIZE.0))?;
    let row = limits(&chain);
    assert_eq!(
        (
            row.maxUiEvents,
            row.maxServicesPerTransaction,
            row.maxCallDepth,
            row.maxBlockSize
        ),
        (
            MIN_UI_EVENTS,
            Some(SERVICES.0),
            Some(CALL_DEPTH.0),
            BLOCK_SIZE.0
        )
    );

    // THE THIRD IS NAMED AND DECIDED THERE. Each account gets a third
    // folder, so the oldest is taken out of the files of each.
    let third = &releases[2];
    println!(
        "MEASURE bytes of the release as it is named {}",
        psio::to_pssz(&(third.clone(),)).len()
    );
    let id = name_release(&chain, A, third).get()?;
    chain.take_events();
    let (block, _) = here(&chain);
    let trace = push_signed(
        &chain,
        vec![proposing(A, &Change::Upgrade { release: id })],
        &[],
    );
    if let Some(why) = trace.error_text() {
        panic!("the largest upgrade is refused at the floors: {why}");
    }
    let (deepest, services) = walked(&trace);
    let events = chain.take_events();
    let of_kind = |kind: u32| {
        events
            .iter()
            .filter(|e| e.blockNum == block && e.kind == kind)
            .count()
    };
    println!(
        "MEASURE the upgrade of {} accounts and {} code files",
        third.accounts.0.len(),
        third
            .accounts
            .0
            .iter()
            .map(|of| of.code.0.len())
            .sum::<usize>(),
    );
    println!(
        "MEASURE nested calls {} of {}: {}",
        deepest.len() - 1,
        CALL_DEPTH.0,
        listed(&deepest)
    );
    println!(
        "MEASURE services called {} of {}: {}",
        services.len(),
        SERVICES.0,
        listed(&services)
    );
    println!(
        "MEASURE events of its block: UI {} of {MIN_UI_EVENTS}, history {} of {}",
        of_kind(0),
        of_kind(1),
        row.maxHistoryEvents
    );
    let mut said_by: Vec<(AccountNumber, usize)> = Vec::new();
    for event in events.iter().filter(|e| e.blockNum == block && e.kind == 0) {
        match said_by.iter_mut().find(|(by, _)| *by == event.service) {
            Some((_, count)) => *count += 1,
            None => said_by.push((event.service, 1)),
        }
    }
    let said_by: Vec<String> = said_by.iter().map(|(by, n)| format!("{by} {n}")).collect();
    println!("MEASURE UI events by who said them: {}", said_by.join(", "));
    assert!(
        2 * of_kind(0) <= MIN_UI_EVENTS as usize,
        "the floor of the UI events has not twice what the largest upgrade emits"
    );
    let result = Proposed(trace).get()?;
    assert_eq!(ended(&chain, result), Some((APPLIED, 1, 0)));
    assert!(all_run(3));
    for of in &third.accounts.0 {
        let kept = [0, 1, 2].map(|n| {
            let mut was = releases[n].accounts.0.iter();
            let folder = was.find(|was| was.account == of.account).unwrap();
            keeps(&chain, of.account, &folder.folder)
        });
        assert_eq!(kept, [false, true, true], "{}", of.account);
    }

    // GOING BACK FROM IT is made there too.
    decide(&chain, Change::GoBack(result))?;
    assert!(all_run(2));

    // AND EACH LIMIT IS RAISED AGAIN from the floors.
    decide(&chain, Change::MaxBlockSize(BLOCK_SIZE.0 + 1))?;
    decide(&chain, Change::MaxCallDepth(CALL_DEPTH.0 + 1))?;
    decide(&chain, Change::MaxServices(SERVICES.0 + 1))?;
    decide(&chain, Change::MaxUiEvents(MIN_UI_EVENTS + 1))?;
    Ok(())
}

// ---------------------------------------------------------------------
// What is voted is what is seated (the second reading, A2).

/// S36. A CANDIDATE THAT CHANGES ITS KEY TAKES ITS OPEN ADMISSION WITH
/// IT. The producers vote on an account; the seat is the account's
/// registration as it is when the last yes is counted. So a
/// registration that changes the key (another key, or none in place of
/// one) ends the open decision to admit its account as void, in the
/// same action, with the votes it had, as leaving does (S12): the
/// producers propose the admission again, of the seat as it now is.
/// Another address under the same key changes nothing of the seat, and
/// the decision stays open.
///
/// The scenario it is written from: X registers a proven key, one of
/// the two yes that admit it is given, and X registers no key before
/// the second. The second yes finds no decision, and no seat is made.
///
/// Fault it catches: the open admission left alone when the key changes
/// (the last yes seats a key, or no key, that no voter saw).
#[psibase::test_case(packages("Producers"))]
fn a_changed_key_ends_the_open_admission(chain: psibase::Chain) -> Result<(), psibase::Error> {
    const NO_SUCH_DECISION: &str = "no such decision";
    const ELSEWHERE: &str = "https://elsewhere.example";
    network(&chain, &[B, C], false)?;
    chain.new_account(X)?;
    let (first, second) = (key(31), key(32));
    register_key(&chain, X, &first)?;
    let id = propose(&chain, A, Change::Admit(X)).get()?;
    assert_eq!(decision(&chain, id).expect("open").yes, vec![A]);

    // Another address, the same key: the seat voted on is the same.
    send(
        &chain,
        registering(X, ELSEWHERE, &claim_of(&chain, &first), &[]),
    )
    .get()?;
    assert_eq!(decision(&chain, id).expect("open").yes, vec![A]);
    assert_eq!(outcome(&chain, id), None);
    said(&chain);

    // NO KEY in place of the key.
    let (block, at) = here(&chain);
    register(&chain, X, ELSEWHERE).get()?;
    assert_eq!(decision(&chain, id), None);
    assert_eq!(
        outcome(&chain, id),
        Some(Outcome {
            id,
            change: Change::Admit(X),
            outcome: VOID,
            yes: 1,
            no: 0,
            block,
            at,
        })
    );
    assert_eq!(
        said(&chain),
        vec![
            to_anybody(block, keyless(X, ELSEWHERE)),
            to_anybody(
                block,
                decided(id, &Change::Admit(X), (VOID, 1, 0), block, at)
            ),
        ]
    );
    // The yes that would have seated it.
    vote(&chain, B, id, YES).match_error(NO_SUCH_DECISION)?;
    assert_eq!(pending(&chain), None);
    assert_eq!(in_force(&chain), vec![A, B, C]);

    // ANOTHER KEY in place of a key: the same.
    register_key(&chain, X, &first)?;
    let id = propose(&chain, A, Change::Admit(X)).get()?;
    register_key(&chain, X, &second)?;
    assert_eq!(decision(&chain, id), None);
    assert_eq!(ended(&chain, id), Some((VOID, 1, 0)));
    vote(&chain, B, id, YES).match_error(NO_SUCH_DECISION)?;
    assert_eq!(pending(&chain), None);

    // Proposed again, it is admitted with the key it has registered.
    let id = propose(&chain, A, Change::Admit(X)).get()?;
    vote(&chain, B, id, YES).get()?;
    assert_eq!(ended(&chain, id), Some((APPLIED, 2, 0)));
    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, B, C, X]);
    assert_eq!(key_in_force(&chain, X), claim_of(&chain, &second));
    Ok(())
}

/// S37. A REGISTRATION WITH NO KEY IS NO SEAT BESIDE A KEY. A seat with
/// no key is signed for by whoever reaches the network; that is a test
/// chain's seat, and every seat of such a chain is one. While a producer
/// in force has a key a candidate with no key is not admitted, alone or
/// in a set: refused when it is proposed, in this service's words, and
/// void where the registration lost its key while the decision was
/// open. A producer in force keeps the seat it has, with a key or
/// without.
///
/// Fault it catches: the candidate's key not asked about (a seat that
/// anybody signs for is made among seats that have keys).
#[psibase::test_case(packages("Producers"))]
fn a_registration_with_no_key_is_no_seat_beside_a_key(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    network(&chain, &[B], false)?;
    candidate(&chain, X)?;
    candidate(&chain, Y)?;
    let of_b = key(41);
    register_key(&chain, B, &of_b)?;
    send(&chain, taking(B)).get()?;
    settle(&chain);
    assert_eq!(key_in_force(&chain, B), claim_of(&chain, &of_b));
    assert_eq!(key_in_force(&chain, A), Claim::default());

    // Refused when proposed, alone and in a set, and nothing is open.
    let refused = |change: Change| propose(&chain, A, change).match_error(NO_KEY_BESIDE_ONE);
    refused(Change::Admit(X))?;
    refused(set_of(false, &[A, B, X]))?;
    assert_eq!(pending(&chain), None);

    // A set that names Y is open while Y has a proven key; Y registers
    // none, and the yes that would have carried the set ends it as void.
    let of_y = key(42);
    register_key(&chain, Y, &of_y)?;
    let set = propose(&chain, A, set_of(false, &[A, B, Y])).get()?;
    register(&chain, Y, &address(Y)).get()?;
    assert!(decision(&chain, set).is_some());
    vote(&chain, B, set, YES).get()?;
    assert_eq!(ended(&chain, set), Some((VOID, 2, 0)));
    assert_eq!(pending(&chain), None);

    // With a proven key X is admitted; A, in force with no key, keeps
    // the seat it has.
    let of_x = key(43);
    register_key(&chain, X, &of_x)?;
    let both = propose(&chain, A, set_of(false, &[A, B, X])).get()?;
    assert_eq!(both, set + 1, "a refused proposal took a number");
    vote(&chain, B, both, YES).get()?;
    assert_eq!(ended(&chain, both), Some((APPLIED, 2, 0)));
    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, B, X]);
    assert_eq!(key_in_force(&chain, X), claim_of(&chain, &of_x));
    assert_eq!(key_in_force(&chain, A), Claim::default());
    Ok(())
}

const NO_KEY_BESIDE_ONE: &str = "xavier has registered no key, and a producer has one";

/// S41. NOR BESIDE A KEY OF THE SET THAT WAITS. Nobody has a key, and an
/// admission of X, which has none, is open with one yes of two. B
/// registers a key; in one block it takes it and gives the second yes.
/// The set that waits has B's key, so the admission has nothing to
/// decide: it ends as void, and the set that takes over is the two with
/// B's key. Proposed in the blocks the set waits, the same admission is
/// refused in the same words.
///
/// Fault it catches: the key asked about in the set in force only (a
/// producer takes its key and, in the same block, the yes is given that
/// admits a candidate with none: the set that takes over has both).
#[psibase::test_case(packages("Producers"))]
fn nor_beside_a_key_of_the_set_that_waits(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let in_block = |action: Action| Sent(push_in_block(&chain, vec![action], &[])).get();
    network(&chain, &[B], false)?;
    candidate(&chain, X)?;
    let admit = propose(&chain, A, Change::Admit(X)).get()?;
    let of_b = key(44);
    register_key(&chain, B, &of_b)?;

    in_block(taking(B))?;
    in_block(voting(B, admit, YES))?;
    assert_eq!(ended(&chain, admit), Some((VOID, 2, 0)));
    assert_eq!(pending(&chain), Some(vec![A, B]));
    chain.start_block();
    assert!(pending(&chain).is_some(), "the set took over in one block");
    propose(&chain, A, Change::Admit(X)).match_error(NO_KEY_BESIDE_ONE)?;
    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, B]);
    assert_eq!(key_in_force(&chain, B), claim_of(&chain, &of_b));
    Ok(())
}

/// S38. ONE PRODUCER DOES NOT TAKE AWAY AN UPGRADE'S WAY BACK (the
/// second reading, A3). Every decision that ends is a result, one its
/// proposer took back too, and the results kept are the last 32. What an
/// upgrade keeps of the way back is no part of that count: one producer
/// of two opens a decision and takes it back 32 times, the upgrade's
/// result leaves the 32, and the going back from that upgrade is still
/// decided and made.
///
/// Fault it catches: what an upgrade kept erased with its result (one
/// producer, alone and in one block's worth of transactions, takes from
/// the others the going back from an upgrade that went wrong).
#[psibase::test_case(packages("Producers"))]
fn one_producer_does_not_take_away_the_way_back(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    settle(&chain);
    chain.new_account(X)?;
    let wren = account!("wren");
    owned_by_root(&chain, wren)?;
    let module = module_of(&chain, PRODUCERS);
    let mut releases = Vec::new();
    for n in 1u8..=2 {
        let code = marked(&module, format!("{wren} {n}").as_bytes());
        let page = format!("<p>{wren} {n}</p>");
        let tree = app_folder(wren, &[(&service_file(wren), &code)], &page);
        let out = publish(&chain, X, &format!("/release-{n}"), &tree);
        let says = of_account(&out, wren, &[(0, &service_file(wren), &code)]);
        releases.push(release_of(&out, &n.to_string(), vec![says]));
    }
    let runs =
        |n: usize| code_of(&chain, wren) == Some(releases[n - 1].accounts.0[0].code.0[0].hash);
    let mut upgrades = Vec::new();
    for release in &releases {
        let id = name_release(&chain, A, release).get()?;
        upgrades.push(decide(&chain, Change::Upgrade { release: id })?);
    }
    let second = upgrades[1];
    assert!(runs(2));
    assert!(upgraded(&chain, second).is_some());

    // Two producers from here on: one yes decides nothing.
    network(&chain, &[B], false)?;
    for n in 0..32u8 {
        let open = propose(&chain, A, Change::MaxProducers(20 + n % 2)).get()?;
        withdraw(&chain, A, open).get()?;
        assert_eq!(ended(&chain, open), Some((WITHDRAWN, 1, 0)));
    }
    // The upgrade's result has left the 32 that are kept.
    assert_eq!(outcome(&chain, second), None);

    let back = propose(&chain, A, Change::GoBack(second)).get()?;
    vote(&chain, B, back, YES).get()?;
    assert_eq!(ended(&chain, back), Some((APPLIED, 2, 0)));
    assert!(runs(1));
    assert_eq!(front_page(&chain, wren), (200, format!("<p>{wren} 1</p>")));
    Ok(())
}

/// S39. THE ACCOUNT A DECISION WOULD FREEZE IS NOT TOLD BEFORE THE VOTE
/// CARRIES (the second reading, B2). An open decision and its votes are
/// sent to the producers in force and to the candidate of an admission
/// (S15), and to nobody else: of a `Freeze` or an `Unfreeze` the account
/// it names is sent neither the proposal nor a vote. The end is said to
/// anybody, as every decision's is.
///
/// Fault it catches: the account a decision names taken for one of its
/// readers whatever the kind (an account learns that its freezing is
/// being voted on, and by whom, while it can still act).
#[psibase::test_case(packages("Producers"))]
fn the_account_to_freeze_is_not_told_before_the_vote_carries(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    chain.new_account(X)?;
    said(&chain);
    let producers = [A, B, C];

    for change in [Change::Freeze(X), Change::Unfreeze(X)] {
        let (block, at) = here(&chain);
        let id = propose(&chain, A, change.clone()).get()?;
        assert_eq!(
            said(&chain),
            vec![to(block, &producers, proposed(id, &change, A, at))]
        );
        let voted = |voter, vote| ProducersUi::Voted { id, voter, vote };
        let (block, _) = here(&chain);
        vote(&chain, B, id, NO).get()?;
        assert_eq!(said(&chain), vec![to(block, &producers, voted(B, NO))]);
        // The vote that carries it: the vote, then the end.
        let (block, at) = here(&chain);
        vote(&chain, C, id, YES).get()?;
        assert_eq!(
            said(&chain),
            vec![
                to(block, &producers, voted(C, YES)),
                to_anybody(block, decided(id, &change, (APPLIED, 2, 1), block, at)),
            ]
        );
    }
    assert!(!held(&chain, X));
    Ok(())
}

/// S40. NOTHING IS DONE AS A HELD ACCOUNT, BY ITS BASE ACCOUNT EITHER. X
/// has a numbered sub-account, and runs any action as it unasked
/// (Transact's `runAs`): it sets the sub-account's auth service. A
/// decision freezes the sub-account. While it is held X is refused as
/// anybody is, and the sub-account's auth service stays what it was;
/// what is sent as the sub-account is refused, and a second `Freeze` of
/// it is refused as frozen already. An `Unfreeze` releases it: X runs
/// as it again, and it sends.
///
/// Fault it catches: the base of a sub-account taken unasked whatever
/// the hold (X sets the held sub-account's auth service and acts as it
/// at will: a hold the base account walks around).
#[psibase::test_case(packages("Producers"))]
fn nothing_is_done_as_a_held_sub_account_by_its_base_either(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    settle(&chain);
    chain.new_account(X)?;
    let sub = account!("xavier+1");
    let was = auth_service_of(&chain, X);
    accounts::Wrapper::push_from(&chain, X)
        .newAccount(sub, was, NewAccountMode::RequireNew)
        .get()?;
    chain.start_block();
    let sent_as_sub = || accounts::Wrapper::push_from(&chain, sub).setAuthServ(was);
    let by_its_base = |auth_service: AccountNumber| {
        transact::Wrapper::push_from(&chain, X).runAs(
            accounts::Wrapper::pack_from(sub).setAuthServ(auth_service),
            vec![],
        )
    };

    // X sets its sub-account's auth service: to another, and back.
    for auth_service in [AUTH_NONE, was] {
        by_its_base(auth_service).get()?;
        chain.start_block();
        assert_eq!(auth_service_of(&chain, sub), auth_service);
    }

    decide(&chain, Change::Freeze(sub))?;
    assert!(held(&chain, sub));
    by_its_base(AUTH_NONE).match_error(NOT_AUTHORIZED)?;
    assert_eq!(auth_service_of(&chain, sub), was);
    assert!(held(&chain, sub));
    sent_as_sub().match_error(&held_words(sub))?;
    propose(&chain, A, Change::Freeze(sub)).match_error("xavier+1 is frozen already")?;

    decide(&chain, Change::Unfreeze(sub))?;
    assert!(!held(&chain, sub));
    by_its_base(AUTH_NONE).get()?;
    chain.start_block();
    assert_eq!(auth_service_of(&chain, sub), AUTH_NONE);
    by_its_base(was).get()?;
    chain.start_block();
    sent_as_sub().get()?;
    Ok(())
}

// ---------------------------------------------------------------------
// The joint account over a transaction, and the keys of a set (tests
// the C++ tester had and no Rust test did: the second reading, 10, 11).

/// What S42 and S43 run: the producers `A` and `others`, each account
/// answering to a key of its own; a transaction of the joint account
/// under the keys of the LAST `too_few` of them is refused and changes
/// nothing, and under the keys of the last `too_few + 1` it is taken.
/// (The last, so that the count is not reached by the first asked.)
fn the_joint_account_takes(
    chain: &Chain,
    others: &[AccountNumber],
    bft: bool,
    too_few: usize,
) -> Result<(), psibase::Error> {
    network(chain, others, bft)?;
    let producers = in_force(chain);
    let keys: Vec<SigningKey> = (0..producers.len()).map(|n| key(60 + n as u8)).collect();
    for (producer, key) in producers.iter().zip(&keys) {
        keyed(chain, *producer, key);
    }
    let last = |n: usize| -> Vec<&SigningKey> { keys[keys.len() - n..].iter().collect() };
    let was = snapshot_interval(chain);
    assert_ne!(was, Some(600));

    push_signed(chain, vec![as_the_joint_account(600)], &[]).match_error(NOT_THE_SENDERS)?;
    push_signed(chain, vec![as_the_joint_account(600)], &last(too_few))
        .match_error(NOT_THE_SENDERS)?;
    assert_eq!(snapshot_interval(chain), was);
    push_signed(chain, vec![as_the_joint_account(600)], &last(too_few + 1)).ok()?;
    assert_eq!(snapshot_interval(chain), Some(600));
    Ok(())
}

/// S42. THE JOINT ACCOUNT TAKES A MAJORITY OF THREE UNDER CFT: a
/// transaction sent as `producers+3` under one producer's account key
/// is refused, and under two it is taken. As many as carry a decision.
///
/// Fault it catches: the count held to one fewer than the set needs
/// (one producer of three acts as all of them).
#[psibase::test_case(packages("Producers"))]
fn the_joint_account_takes_two_of_three_under_cft(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    the_joint_account_takes(&chain, &[B, C], false, 1)
}

/// S43. AND THREE OF FOUR UNDER BFT: under two producers' account keys
/// the transaction is refused, and under three it is taken.
///
/// Fault it catches: as S42's (two of four act as all of them).
#[psibase::test_case(packages("Producers"))]
fn the_joint_account_takes_three_of_four_under_bft(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    the_joint_account_takes(&chain, &[B, C, D], true, 2)
}

/// S48. A HELD PRODUCER IS NOT COUNTED IN THE JOINT ACCOUNT. The joint
/// account asks, of each producer, the service that decides for its
/// account: while the accounts service holds the account that is the
/// accounts service, which answers no. Three producers under CFT: with C
/// held, a transaction of the joint account under the keys of B and C is
/// refused and under those of A and B it is taken; released, the keys of
/// B and C carry again. (No decision freezes a producer, S26: the hold
/// here is the accounts service's own action, sent as its account under
/// two producers' keys.)
///
/// Fault it catches: the producer's auth service asked whatever the
/// hold (a held account's key still acts in the joint account).
#[psibase::test_case(packages("Producers"))]
fn a_held_producer_is_not_counted_in_the_joint_account(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false)?;
    let (of_a, of_b, of_c) = (key(81), key(82), key(83));
    for (producer, key) in [(A, &of_a), (B, &of_b), (C, &of_c)] {
        keyed(&chain, producer, key);
    }
    let as_accounts = |action: Action| push_signed(&chain, vec![action], &[&of_a, &of_b]);

    push_signed(&chain, vec![as_the_joint_account(600)], &[&of_b, &of_c]).ok()?;
    assert_eq!(snapshot_interval(&chain), Some(600));

    as_accounts(accounts::Wrapper::pack_from(ACCOUNTS).freeze(vec![C], None)).ok()?;
    assert!(held(&chain, C));
    push_signed(&chain, vec![as_the_joint_account(700)], &[&of_b, &of_c])
        .match_error(NOT_THE_SENDERS)?;
    assert_eq!(snapshot_interval(&chain), Some(600));
    push_signed(&chain, vec![as_the_joint_account(700)], &[&of_a, &of_b]).ok()?;
    assert_eq!(snapshot_interval(&chain), Some(700));

    as_accounts(accounts::Wrapper::pack_from(ACCOUNTS).unfreeze(vec![C], None)).ok()?;
    assert!(!held(&chain, C));
    push_signed(&chain, vec![as_the_joint_account(800)], &[&of_b, &of_c]).ok()?;
    assert_eq!(snapshot_interval(&chain), Some(800));
    Ok(())
}

/// S44. A SEAT'S KEY IS THE ONE ITS ACCOUNT HAS REGISTERED WITH A PROOF.
/// B takes the key it registered; in the same block it registers
/// another, and A takes a key of its own. The set A's key is put into
/// is the one that block decided, with B's seat under the key B took:
/// B's registration is another key now, so that seat's key is one no
/// registration stands behind, and A's action is refused. The set that
/// waits is the one B's key made.
///
/// Fault it catches: a seat's key not held to its account's
/// registration (a set is asked for with a key in it that its account
/// has since given up).
#[psibase::test_case(packages("Producers"))]
fn a_seats_key_is_the_one_its_account_registered(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let in_block = |action: Action| Sent(push_in_block(&chain, vec![action], &[]));
    network(&chain, &[B], false)?;
    let (of_a, first, second) = (key(71), key(72), key(73));
    register_key(&chain, A, &of_a)?;
    register_key(&chain, B, &first)?;

    in_block(taking(B)).get()?;
    let claim = claim_of(&chain, &second);
    let proof = sign(&second, &candidate_key_digest(B, &claim)[..]);
    in_block(registering(B, &address(B), &claim, &proof)).get()?;
    in_block(taking(A)).match_error("The key of bob is not one it registered with a proof")?;
    let next = status(&chain).consensus.next.expect("the set with B's key");
    assert_eq!(key_in(&next.consensus, B), claim_of(&chain, &first));
    assert_eq!(key_in(&next.consensus, A), Claim::default());
    Ok(())
}

/// S45. NO TWO SEATS HAVE ONE KEY. X and Y each register the same key,
/// each with the proof made for its own account. X is admitted; the
/// admission of Y is refused, and the set is what it was.
///
/// Fault it catches: the keys of a set not compared (two seats sign
/// with one key: the node that holds it has two votes of the set).
#[psibase::test_case(packages("Producers"))]
fn no_two_seats_have_one_key(chain: psibase::Chain) -> Result<(), psibase::Error> {
    settle(&chain);
    chain.new_account(X)?;
    chain.new_account(Y)?;
    let shared = key(74);
    register_key(&chain, X, &shared)?;
    register_key(&chain, Y, &shared)?;
    decide(&chain, Change::Admit(X))?;
    settle(&chain);
    assert_eq!(key_in_force(&chain, X), claim_of(&chain, &shared));

    let admit = propose(&chain, A, Change::Admit(Y)).get()?;
    vote(&chain, X, admit, YES).match_error("Two producers have the same key")?;
    assert_eq!(decision(&chain, admit).expect("open").yes, vec![A]);
    assert_eq!(pending(&chain), None);
    Ok(())
}

/// S46. A SEAT'S KEY IS OF CODE THE CHAIN'S RECORD LISTS. A claim names
/// the code that checks it by the code's hash, and the code that may
/// check a producer's signature is what the consensus record lists. It
/// lists the code of an account from the block after the block that
/// marked the account as a verify service.
///
/// In the block that makes a new checker, a key under its code is not
/// registered: the record does not list the code yet, and the service
/// says so. Once the record lists it the key is registered, proven by
/// that code. Then the checker's account loses its mark: the record
/// that follows does not list the code, and the candidate's admission is
/// refused, by the node and in the node's words.
///
/// THE CHECKER HERE IS OTHER CODE THAN THE KEY TYPE'S OWN CHECKER: the
/// same module with a mark in it, so that its hash is another. (The
/// same module under a second account is the code the record lists
/// already: by its hash it is no new checker at all.)
///
/// WHO HOLDS EACH REFUSAL. The first is the service's, said for the
/// sake of whoever registers (`check_listed`, ../lib.rs): with the
/// record not asked there, the registration is taken in that block and
/// this test is red at its first step. The last is the node's rule, in
/// the node's words (`CLAIM_WITHOUT_SERVICE`,
/// rust/node/psinode-native/src/header_validation.rs), asked at the
/// service's put of the status row (`verify_status_change`,
/// rust/node/psinode-native/src/native_functions.rs). The service does
/// not write it a second time, so no fault planted in the service turns
/// that step: the rule is held by the node's own tests
/// (`the_writes_of_a_service_that_would_change_both`,
/// rust/node/psinode-native/tests/replaced_change.rs, and
/// `the_node_refuses_a_set_whose_claim_names_code_the_record_lost`,
/// rust/node/psinode-native/tests/system_services.rs), which go red
/// with the node's check taken out. The step stays here as what the
/// chain does, and with it what the client is told: that what it sent
/// is refused (its cause, read below).
#[psibase::test_case(packages("Producers"))]
fn a_seats_key_is_of_a_checker_the_chain_has(chain: psibase::Chain) -> Result<(), psibase::Error> {
    const NOT_LISTED: &str = "a producer's claim names code the consensus does not list";
    let in_block = |actions: Vec<Action>| push_in_block(&chain, actions, &[]);
    settle(&chain);
    let checker = account!("verify-x");
    chain.new_account(checker)?;
    chain.new_account(X)?;
    let signer = key(75);
    let standard = verifier_for(&public(&signer)).unwrap();
    // (the key type's own checker, marked: other code, which checks the
    // same signatures)
    let module = marked(&module_of(&chain, standard), b"verify-x");
    let marks = |flags: u64| setcode::Wrapper::pack().setFlags(checker, flags);
    let code = setcode::Wrapper::pack_from(checker).setCode(
        checker,
        0,
        0,
        module.len() as u32,
        compress_code_quick(&module).into(),
    );

    // THE BLOCK THAT MAKES THE CHECKER. Its code is stored and its
    // account is marked; the record lists neither until the block ends.
    in_block(vec![code, marks(CodeRow::IS_VERIFY)]).ok()?;
    let hash = chain.code_hash_of(checker).expect("the checker's code");
    assert_ne!(
        Some(hash),
        chain.code_hash_of(standard),
        "the checker is other code than the key type's own"
    );
    let claim = psibase::key_claim(&hash, &public(&signer));
    let proof = sign(&signer, &candidate_key_digest(X, &claim)[..]);
    in_block(vec![registering(X, &address(X), &claim, &proof)]).match_error(NOT_LISTED)?;
    assert!(candidate_row(&chain, X).is_none(), "nothing is registered");
    chain.start_block();
    settle(&chain);

    // THE RECORD LISTS IT: the key is registered, proven by that code.
    send(&chain, registering(X, &address(X), &claim, &proof)).get()?;
    let row = candidate_row(&chain, X).expect("registered");
    assert!(row.proven);
    assert_eq!(row.claim, claim);

    // THE CHECKER LOSES ITS MARK (no seat has a key of it, so the node
    // lets it go), and the record that follows does not list its code.
    // The admission asks for a set with X's key in it.
    in_block(vec![marks(0)]).ok()?;
    chain.start_block();
    settle(&chain);
    let refused = in_block(vec![proposing(A, &Change::Admit(X))])
        .match_error("a producer's claim names a verify service the chain does not have yet")?;
    // WHAT THE CLIENT IS TOLD: that what it sent is refused, and not
    // that the node failed. The node says who refused by a cause, and
    // the client library reads it (rust/psibase/src/rpc.rs,
    // `CAUSES_NOT_OF_WHAT_WAS_SENT`): with 1 (`timeout`) or 12 (`node`,
    // which is also what a refusal with no cause is handed as) it
    // reports the node's words and no refusal (`Error::Message`); with
    // any other, a refusal (`Error::ExecutionFailed`). This one is the
    // node's `argument` (8 in doc/consensus/host-api.json), as its
    // other refusals of a set that is asked for are.
    assert_eq!(refused.cause, Some(8), "the cause of the refusal");
    chain.start_block();
    assert_eq!(in_force(&chain), vec![A]);
    assert_eq!(pending(&chain), None);
    // (A key under that code is not registered any more, either.)
    chain.new_account(Y)?;
    let again = psibase::key_claim(&hash, &public(&key(76)));
    let proof = sign(&key(76), &candidate_key_digest(Y, &again)[..]);
    send(&chain, registering(Y, &address(Y), &again, &proof)).match_error(NOT_LISTED)?;
    Ok(())
}

/// S47. A SET OF THE SAME NAMES CHANGES NO KEY. A producer in force
/// keeps the key in force through a decided set, whatever it has
/// registered since: B, whose seat has the key it took, registers
/// another, and the two producers decide the set of the same two names.
/// B's seat has the key it had. What gives a seated producer another
/// key is its own `takeKey`, once a day, or leaving the set and being
/// admitted again.
///
/// Fault it catches: a decided set that takes each seat from its
/// account's registration (a second key in a day, by a vote of the same
/// names; with one producer, by its own yes).
#[psibase::test_case(packages("Producers"))]
fn a_set_of_the_same_names_changes_no_key(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B], false)?;
    let (first, second) = (key(76), key(77));
    register_key(&chain, B, &first)?;
    send(&chain, taking(B)).get()?;
    settle(&chain);
    register_key(&chain, B, &second)?;
    assert_eq!(
        candidate_row(&chain, B).expect("registered").claim,
        claim_of(&chain, &second)
    );

    let same = propose(&chain, A, set_of(false, &[A, B])).get()?;
    vote(&chain, B, same, YES).get()?;
    assert_eq!(ended(&chain, same), Some((APPLIED, 2, 0)));
    let next = status(&chain).consensus.next.expect("the decided set");
    assert_eq!(key_in(&next.consensus, B), claim_of(&chain, &first));
    settle(&chain);
    assert_eq!(key_in_force(&chain, B), claim_of(&chain, &first));
    // (and its own takeKey is held to the day)
    send(&chain, taking(B)).match_error("takes a key of its own at most once a day")?;
    Ok(())
}
