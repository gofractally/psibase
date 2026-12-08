//! FOR TESTS OF SERVICES THAT USE RELAY (gofractally/psibase#2448): real
//! messages between two tester chains in one test process.
//!
//! A test cannot put a message in `relay`'s inbox without a proof. So this
//! crate boots tester chains whose producer has a real key, moves them to
//! BFT, and does what a carrier does: a real `send` on one chain, the
//! events' proof from that chain's `merkle+1`, the checkpoint's proof, a
//! real `checkpoint` and `deliver` on the other, each proof carried as a
//! claim of the transaction with its claim proof and checked by
//! `verify-rly`. The message is then in the inbox of the service it is
//! for: the test calls that service's own action, which takes it.
//!
//! WHAT IS NOT THE NODE'S: a tester chain does not sign. The block
//! signatures and the commits a real producer makes are made here with
//! the producer's key, over the same bytes, for the chain's real headers.
//! A node keeps those signatures in its own records; here the test holds
//! the key.
//!
//! ```ignore
//! let a = TestChain::boot(1, &["RelayTest"]);
//! let b = TestChain::boot(2, &["RelayTest"]);
//! let on_b = register(&b, &a, ALICE)?;   // b accepts messages from a
//! // ... a service on a calls relay.send(b.id, ...) ...
//! carry(&a, &b, on_b, ALICE)?;           // checkpoint and deliver on b: the message is in the inbox
//! // ... the receiving service's own action on b, which calls relay.take(on_b, seq) ...
//! ```
#![allow(non_snake_case)]

use futures::executor::block_on;
use k256::ecdsa::signature::hazmat::PrehashSigner;
use psibase::services::{merkle, producers};
#[allow(unused_imports)]
use psibase::{Push, ServiceWrapper};
use psibase::{account, AccountNumber, Action, BftConsensus, BlockHeader, Chain, Checksum256, Claim, Consensus, ConsensusData, DbId, JointConsensus, PendingConsensus, Producer, SignedTransaction, StatusRow, Transaction, TransactionTrace};
use relay::Carried;
use relay_core::{
    block_signing_hash, channel_id, commit_signing_hash, key_services, message_key, settled, BlockConfirm, ChainId, ChannelId, CheckpointClaim, ClaimProof, CheckpointProof, DescentClaim, DescentProof, EventPath,
    EventsClaim, EventsProof, ProducerChange, ProducerConfirm, RelayClaim, RelayProof, Verifier,
};

/// The producer of every test chain.
pub const PRODUCER: AccountNumber = account!("prod");

/// The range length the test chains are set to: a checkpoint every four
/// blocks.
pub const RANGE: u32 = 4;

/// A secp256k1 key, made from a number.
pub struct Key {
    secret: k256::ecdsa::SigningKey,
}

impl Key {
    pub fn new(seed: u8) -> Key {
        Key { secret: k256::ecdsa::SigningKey::from_slice(&[seed.max(1); 32]).unwrap() }
    }

    /// The key as a producer's claim: `verify-k1` and the public key's
    /// DER SubjectPublicKeyInfo (compressed point).
    pub fn claim(&self) -> Claim {
        let mut spki = vec![0x30, 0x36, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x22, 0x00];
        spki.extend_from_slice(self.secret.verifying_key().to_encoded_point(true).as_bytes());
        Claim { service: account!("verify-k1"), rawData: spki.into() }
    }

    /// The signature `verify-k1` accepts over a hash: 64 bytes, r then s,
    /// s in the low half.
    pub fn sign(&self, hash: &Checksum256) -> Vec<u8> {
        let signature: k256::ecdsa::Signature = self.secret.sign_prehash(hash).unwrap();
        signature.normalize_s().unwrap_or(signature).to_bytes().to_vec()
    }
}

/// One change of producers of a test chain, as found in its headers.
struct Change {
    started: u32,
    ended: u32,
    from: Consensus,
    to: Consensus,
}

/// A tester chain whose producer has a key, with merkle, relay and
/// whatever else was asked installed, running BFT with its one producer.
pub struct TestChain {
    pub chain: Chain,
    /// The key the chain was booted with: its first producer's, and the
    /// one its own accounts answer to throughout.
    pub key: Key,
    /// The chain's id: the id of its first block.
    pub id: ChainId,
    /// The seeds of the keys its producer was given since
    /// (`change_producers`).
    later: std::cell::RefCell<Vec<u8>>,
}

/// One block's messages, proven to their checkpoint's range root.
#[derive(Debug, Clone)]
pub struct Proven {
    pub block: u32,
    pub checkpoint: u32,
    pub claim: EventsClaim,
    pub proof: EventsProof,
    /// The messages, in the order of the claim's leaves.
    pub messages: Vec<Carried>,
}

fn unhex(value: &serde_json::Value) -> Vec<u8> {
    relay_core::unhex(value.as_str().unwrap_or_else(|| panic!("not hex: {value}"))).unwrap()
}

impl TestChain {
    /// Boots a chain. `seed` makes its producer's key, and so its chain
    /// id: two chains of one test take two seeds. `packages`: installed
    /// besides TestDefault, Merkle and Relay.
    pub fn boot(seed: u8, packages: &[&str]) -> TestChain {
        let key = Key::new(seed);
        let chain = Chain::new();
        let block_key = psibase::AnyPublicKey { key: key.claim() };
        let registry = Chain::test_registry();
        let mut names: Vec<String> = vec!["TestDefault".into(), "Merkle".into(), "Relay".into()];
        names.extend(packages.iter().map(|name| name.to_string()));
        let essential = psibase::EssentialServices::with_key(&Some(block_key.clone()));
        let mut services = block_on(psibase::PackageRegistry::resolve(&registry, &names, false, &essential)).unwrap();
        let (boot, later) = psibase::create_boot_transactions(&Some(block_key), &None, PRODUCER, false, psibase::TimePointSec::from_ticks(120), &mut services[..], &essential, 4).unwrap();
        for trx in boot {
            chain.push(&trx).ok().unwrap();
        }
        chain.start_block();
        for (_, group, _) in later {
            for trx in group {
                chain.push(&trx).ok().unwrap();
                chain.start_block();
            }
        }
        chain.start_block();

        let id = chain.kv_get::<StatusRow, _>(StatusRow::DB, &psibase::status_key()).unwrap().unwrap().chainId;
        let this = TestChain { chain, key, id, later: Default::default() };
        // A short range, so that a test reaches a checkpoint in a few
        // blocks.
        this.as_producers(vec![merkle::Wrapper::pack().setRange(RANGE)]).ok().unwrap();
        // Every chain begins crash-tolerant. A chain is proven to another
        // only under BFT: one producer suffices.
        // One change of consensus at a time: whatever the boot announced
        // has ended before the next is asked for.
        this.settle();
        let bft = ConsensusData::BftConsensus(BftConsensus { producers: vec![Producer { name: PRODUCER, auth: this.key.claim(), finality: None }] });
        this.as_producers(vec![producers::Wrapper::pack().setConsensus(bft)]).ok().unwrap();
        this.settle();
        let consensus = this.status().consensus;
        assert!(consensus.next.is_none() && matches!(consensus.current.data, ConsensusData::BftConsensus(_)), "the chain did not settle on BFT");
        this
    }

    /// A CHANGE OF PRODUCERS: the chain's one producer takes the key made
    /// from `seed`, and blocks are finished until the change has ended.
    /// The consensus in force is then another, so a registration made
    /// after it is ANOTHER CHANNEL than one made before it; a channel
    /// held from before follows the change with its next checkpoint.
    pub fn change_producers(&self, seed: u8) {
        self.settle();
        self.later.borrow_mut().push(seed);
        let bft = ConsensusData::BftConsensus(BftConsensus { producers: vec![Producer { name: PRODUCER, auth: Key::new(seed).claim(), finality: None }] });
        self.as_producers(vec![producers::Wrapper::pack().setConsensus(bft)]).ok().unwrap();
        self.settle();
        let consensus = self.status().consensus;
        assert!(consensus.next.is_none() && consensus.current.data.producers()[0].auth == Key::new(seed).claim(), "the change of producers did not end");
    }

    /// A producer's signature over a hash, with the key its claim names.
    fn sign_as(&self, auth: &Claim, hash: &Checksum256) -> Vec<u8> {
        if *auth == self.key.claim() {
            return self.key.sign(hash);
        }
        let later = self.later.borrow();
        let seed = later.iter().find(|seed| Key::new(**seed).claim() == *auth).expect("a producer's key this test chain was not given");
        Key::new(*seed).sign(hash)
    }

    /// Finishes blocks until no change of consensus is pending.
    pub fn settle(&self) {
        for _ in 0..20 {
            self.chain.start_block();
            if self.status().consensus.next.is_none() {
                self.chain.start_block();
                return;
            }
        }
        panic!("a change of consensus did not end in 20 blocks");
    }

    pub fn status(&self) -> StatusRow {
        self.chain.kv_get::<StatusRow, _>(StatusRow::DB, &psibase::status_key()).unwrap().unwrap()
    }

    /// The number of the last finished block.
    pub fn head(&self) -> u32 {
        self.status().head.map_or(0, |head| head.header.blockNum)
    }

    /// A finished block's header.
    pub fn header(&self, number: u32) -> BlockHeader {
        let block = self.chain.kv_get::<psibase::Block, _>(DbId::BlockLog, &number).unwrap().unwrap_or_else(|| panic!("the chain has no block {number}"));
        BlockHeader { authCode: None, ..block.header }
    }

    /// A header's bytes as its block id is the hash of.
    pub fn header_bytes(&self, number: u32) -> Vec<u8> {
        psio::to_pssz(&self.header(number))
    }

    pub fn block_id(&self, number: u32) -> Checksum256 {
        psibase::block_id(&self.header(number))
    }

    /// Finishes blocks until `number` is finished.
    pub fn produce_to(&self, number: u32) {
        while self.head() < number {
            self.chain.start_block();
        }
    }

    /// The first checkpoint block after `block`.
    pub fn checkpoint_after(&self, block: u32) -> u32 {
        (block / RANGE + 1) * RANGE
    }

    /// The changes of producers the chain has had, from its headers.
    fn changes(&self) -> Vec<Change> {
        let head = self.head();
        let mut current = self.header(2).newConsensus.expect("the first block names the first producers");
        let mut changes = Vec::new();
        let mut number = 3;
        while number <= head {
            let Some(to) = self.header(number).newConsensus else {
                number += 1;
                continue;
            };
            let mut ended = number;
            while self.header(ended).commitNum < number {
                ended += 1;
            }
            changes.push(Change { started: number, ended, from: current, to: to.clone() });
            current = to;
            number = ended + 1;
        }
        changes
    }

    /// The consensus a finished block's header names.
    pub fn consensus_at(&self, number: u32) -> JointConsensus {
        let changes = self.changes();
        let mut current = self.header(2).newConsensus.unwrap();
        let mut joint = None;
        for change in &changes {
            if number >= change.started && number <= change.ended {
                joint = Some(JointConsensus { current: change.from.clone(), next: Some(PendingConsensus { consensus: change.to.clone(), blockNum: change.started }) });
            }
            if number > change.ended {
                current = change.to.clone();
            }
        }
        let joint = joint.unwrap_or(JointConsensus { current, next: None });
        assert_eq!(psibase::sha256(&psio::to_pssz(&joint)), self.header(number).consensusState, "block {number} names another consensus than its headers give");
        joint
    }

    /// THE COMMITS A PRODUCER MAKES FOR A BLOCK, as the node keeps them: by
    /// the set in office, and during a change by the incoming set too.
    pub fn confirm(&self, number: u32) -> BlockConfirm {
        let joint = self.consensus_at(number);
        let id = self.block_id(number);
        let commits = |consensus: &Consensus| -> Vec<ProducerConfirm> {
            consensus
                .data
                .producers()
                .iter()
                .map(|producer| ProducerConfirm { producer: producer.name, signature: self.sign_as(&producer.auth, &commit_signing_hash(&id, producer.name, &producer.auth)) })
                .collect()
        };
        BlockConfirm { blockNum: number, commits: commits(&joint.current), nextCommits: joint.next.as_ref().map(|next| commits(&next.consensus)), aggregate: None, nextAggregate: None }
    }

    fn change_proof(&self, change: &Change) -> ProducerChange {
        let ended = self.header_bytes(change.ended);
        match change.from.data {
            // Out of a crash-tolerant set: the block signature of the
            // last header.
            ConsensusData::CftConsensus(_) => ProducerChange {
                started: self.header_bytes(change.started),
                committed: Vec::new(),
                ended,
                confirm: None,
                signature: Some(self.key.sign(&block_signing_hash(&self.block_id(change.ended)))),
                finality: None,
            },
            ConsensusData::BftConsensus(_) => {
                ProducerChange { started: self.header_bytes(change.started), committed: ended.clone(), ended, confirm: Some(self.confirm(change.ended)), signature: None, finality: None }
            }
        }
    }

    /// THAT THIS CHAIN'S PRODUCERS DESCEND FROM ITS CHAIN ID: what
    /// registering it on another chain carries.
    pub fn descent(&self) -> (DescentClaim, DescentProof) {
        let changes = self.changes();
        let last = changes.last().map_or_else(|| self.header(2).newConsensus.unwrap(), |change| change.to.clone());
        let claim = DescentClaim {
            chain: self.id,
            consensus: settled(&last),
            changes: changes.len() as u32,
            anyOneProducer: matches!(last.data, ConsensusData::CftConsensus(_)),
            verifiers: key_services(&last).unwrap().into_iter().map(|(service, codeHash)| Verifier { service, codeHash }).collect(),
        };
        let proof = DescentProof { first: self.header_bytes(2), changes: changes.iter().map(|change| self.change_proof(change)).collect() };
        (claim, proof)
    }

    /// THE CLAIM AND PROOF OF A CHECKPOINT, for a chain that holds the
    /// consensus `held` for this one: the changes of producers since, the
    /// checkpoint block's header and its commits, and the range-root
    /// leaf's place.
    pub fn checkpoint(&self, number: u32, held: &Checksum256) -> (CheckpointClaim, CheckpointProof) {
        let joint = self.consensus_at(number);
        let to = settled(&joint.current);
        let all = self.changes();
        // The changes after the consensus held, up to the one in office
        // at the checkpoint.
        let mut following: Vec<&Change> = Vec::new();
        let mut from = None;
        if *held != to {
            let mut seen = false;
            for change in &all {
                if settled(&change.from) == *held {
                    seen = true;
                    from = Some(psio::to_pssz(&JointConsensus { current: change.from.clone(), next: None }));
                }
                if seen && change.ended < number {
                    following.push(change);
                }
            }
            assert!(seen, "the consensus held is not one this chain had");
        }
        // The range-root leaf: the first leaf of the checkpoint block.
        let key = relay_core::hex(&merkle_core::range::range_root_key(number));
        let reply = self.query(merkle::SERVICE, &format!("proofAt(emitter: \"merkle\", key: \"{key}\", block: {number}, event: 0)"));
        let receipt = merkle_core::Receipt::from_json(reply["proofAt"].as_str().unwrap_or_else(|| panic!("checkpoint {number} has no range root: {reply}"))).unwrap();
        let range_root: Checksum256 = relay_core::unhex32(&receipt.leaf.value).unwrap();
        let siblings: Vec<Checksum256> = receipt.path.iter().map(|hash| relay_core::unhex32(hash).unwrap()).collect();
        let header = self.header(number);
        let claim = CheckpointClaim { chain: self.id, fromConsensus: *held, toConsensus: to, changes: following.len() as u32, checkpoint: number, rangeRoot: range_root };
        let proof = CheckpointProof {
            changes: following.iter().map(|change| self.change_proof(change)).collect(),
            consensus: psio::to_pssz(&joint),
            headers: vec![psio::to_pssz(&header)],
            confirm: self.confirm(number),
            partitionRoots: vec![header.eventMerkleRoot],
            path: EventPath { event: receipt.event as u16, partition: 0, count: receipt.count, siblings },
            from: if following.is_empty() { None } else { from },
        };
        (claim, proof)
    }

    /// A query of a service's GraphQL, as anyone may ask it.
    pub fn query(&self, service: AccountNumber, query: &str) -> serde_json::Value {
        let reply: serde_json::Value = self.chain.graphql(service, &format!("query {{ {query} }}")).unwrap();
        assert!(reply["errors"].is_null(), "{query}: {reply}");
        reply["data"].clone()
    }

    /// The messages numbered `seqs` from this chain to `to`, proven to
    /// their checkpoints: what `merkle+1`'s `proofs` gives a carrier.
    /// Messages whose checkpoint has not been produced are left out.
    pub fn messages(&self, to: &ChainId, seqs: std::ops::Range<u64>) -> Vec<Proven> {
        let keys: Vec<String> = seqs.map(|seq| format!("\"{}\"", relay_core::hex(&message_key(to, seq)))).collect();
        // A tester chain keeps none of a node's records of commits, so its
        // merkle+1 is asked for the events' proofs only: every checkpoint
        // is named as held, and this crate makes the checkpoints' proofs.
        let mut held: Vec<String> = Vec::new();
        for key in &keys {
            let names = self.query(merkle::SERVICE, &format!("events(emitter: \"relay\", key: {key}) {{ block }}"));
            if let Some(block) = names["events"].as_array().and_then(|names| names.last()).and_then(|name| name["block"].as_u64()) {
                held.push(self.checkpoint_after(block as u32).to_string());
            }
        }
        let reply = self.query(
            merkle::SERVICE,
            &format!(
                "proofs(relay: \"relay\", keys: [{}], changesKnown: 0, checkpointsHeld: [{}]) {{ found {{ key value }} proven {{ block checkpoint keys claim proof }} waiting {{ key why checkpoint }} }}",
                keys.join(", "),
                held.join(", ")
            ),
        );
        let found = reply["proofs"]["found"].as_array().unwrap().clone();
        reply["proofs"]["proven"]
            .as_array()
            .unwrap()
            .iter()
            .map(|proven| {
                let RelayClaim::Events(claim) = psio::from_pssz::<RelayClaim>(&unhex(&proven["claim"])).unwrap() else { panic!("not an events claim") };
                let RelayProof::Events(proof) = psio::from_pssz::<RelayProof>(&unhex(&proven["proof"])).unwrap() else { panic!("not an events proof") };
                let messages = proven["keys"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|key| Carried { key: unhex(key), message: unhex(&found.iter().find(|event| event["key"] == *key).unwrap()["value"]) })
                    .collect();
                Proven { block: proven["block"].as_u64().unwrap() as u32, checkpoint: proven["checkpoint"].as_u64().unwrap() as u32, claim, proof, messages }
            })
            .collect()
    }

    /// PUSHES A TRANSACTION SIGNED BY THE CHAIN'S PRODUCER: what an act of
    /// the chain's own accounts needs (`merkle`, `producers`, and
    /// `producers+3` for `relay.endorse`), since on a chain whose producer
    /// has a key those accounts answer to that key. The actions name
    /// their senders.
    pub fn as_producers(&self, actions: Vec<Action>) -> TransactionTrace {
        let trace = self.as_producers_in_block(actions);
        self.chain.start_block();
        trace
    }

    /// The same, leaving the block open.
    pub fn as_producers_in_block(&self, actions: Vec<Action>) -> TransactionTrace {
        let mut trx = Transaction { tapos: Default::default(), actions, claims: vec![self.key.claim()] };
        self.chain.fill_tapos(&mut trx, 2);
        let packed = psio::to_pssz(&trx);
        let signature = self.key.sign(&psibase::sha256(&packed));
        self.chain.push(&SignedTransaction { transaction: psio::pssz::Nested::unchecked(packed), proofs: vec![signature.into()], subjectiveData: None })
    }

    /// Creates an account that accepts any sender (it signs nothing), as
    /// `psibase::Chain::new_account` does on a chain whose producer has no
    /// key: here creating an account is an act of the chain's own.
    pub fn new_account(&self, account: AccountNumber) -> Result<(), anyhow::Error> {
        use psibase::services::accounts;
        self.as_producers(vec![accounts::Wrapper::pack().newAccount(account, account!("auth-any"), accounts::NewAccountMode::KeepExisting)]).ok()?;
        Ok(())
    }

    /// PUSHES A TRANSACTION WITH THESE CLAIMS AND CLAIM PROOFS AS THEY
    /// ARE: for a test that gives a claim or a proof relay's carriers
    /// never would.
    pub fn post_raw(&self, claims: Vec<Claim>, proofs: Vec<Vec<u8>>, actions: Vec<Action>) -> TransactionTrace {
        let mut trx = Transaction { tapos: Default::default(), actions, claims };
        self.chain.fill_tapos(&mut trx, 2);
        let trace = self.chain.push(&SignedTransaction { transaction: psio::pssz::Nested::new(&trx).unwrap(), proofs: proofs.into_iter().map(Into::into).collect(), subjectiveData: None });
        self.chain.start_block();
        trace
    }

    /// PUSHES A TRANSACTION THAT CARRIES RELAY PROOFS: each claim's digest
    /// goes in the transaction's claims, and the claim with its proof
    /// beside it, exactly where a signature goes. The actions carry the
    /// claims as arguments (`actions_for`). The trace says whether it was
    /// accepted.
    pub fn post(&self, proofs: &[(RelayClaim, RelayProof)], actions: Vec<Action>) -> TransactionTrace {
        let mut trx = Transaction { tapos: Default::default(), actions, claims: proofs.iter().map(|(claim, _)| claim.to_claim()).collect() };
        self.chain.fill_tapos(&mut trx, 2);
        let trace = self.chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: proofs.iter().map(|(claim, proof)| ClaimProof::pack(claim, proof).into()).collect(),
            subjectiveData: None,
        });
        self.chain.start_block();
        trace
    }

    /// The same, leaving the block open: for a test that puts two
    /// transactions in one block (with `chain.set_auto_block_start(false)`).
    pub fn post_in_block(&self, proofs: &[(RelayClaim, RelayProof)], actions: Vec<Action>) -> TransactionTrace {
        let mut trx = Transaction { tapos: Default::default(), actions, claims: proofs.iter().map(|(claim, _)| claim.to_claim()).collect() };
        self.chain.fill_tapos(&mut trx, 2);
        self.chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: proofs.iter().map(|(claim, proof)| ClaimProof::pack(claim, proof).into()).collect(),
            subjectiveData: None,
        })
    }

    /// The channel this chain holds for `of`, as its relay's query says.
    pub fn channel_of(&self, of: &ChainId) -> Option<ChannelId> {
        let reply = self.query(relay::SERVICE, "chains { channel chain }");
        reply["chains"].as_array().unwrap().iter().find(|row| unhex(&row["chain"]) == of.to_vec()).map(|row| unhex(&row["channel"]).try_into().unwrap())
    }

    /// What this chain's relay says of a channel: the consensus held and
    /// the first message number not delivered.
    pub fn channel_state(&self, channel: &ChannelId) -> (Checksum256, u64) {
        let reply = self.query(relay::SERVICE, "chains { channel consensus nextSeq }");
        let row = reply["chains"].as_array().unwrap().iter().find(|row| unhex(&row["channel"]) == channel.to_vec()).expect("no such channel").clone();
        (unhex(&row["consensus"]).try_into().unwrap(), row["nextSeq"].as_str().unwrap().parse().unwrap())
    }
}

/// REGISTERS `of` ON `on`: `on` then accepts messages proven from `of`.
/// The transaction carries the proof that `of`'s producers descend from
/// its chain id.
pub fn register(on: &TestChain, of: &TestChain, by: AccountNumber) -> Result<ChannelId, anyhow::Error> {
    let (claim, proof) = of.descent();
    let action = relay::Wrapper::pack_from(by).register(of.id, "test".into(), claim.clone());
    let channel = channel_id(&of.id, &claim.consensus);
    on.post(&[(RelayClaim::Descent(claim), RelayProof::Descent(proof))], vec![action]).ok()?;
    Ok(channel)
}

/// THE RELAY ACTION EACH CLAIM STANDS UNDER, in the claims' order, as
/// `by`: `checkpoint(channel, claim)` for a checkpoint claim,
/// `deliver(channel, claim, messages)` for an events claim, and
/// `register(chain, "test", claim)` for a descent claim.
pub fn actions_for(channel: ChannelId, by: AccountNumber, proofs: &[(RelayClaim, RelayProof)], messages: &[Carried]) -> Vec<Action> {
    proofs
        .iter()
        .map(|(claim, _)| match claim {
            RelayClaim::Checkpoint(claim) => relay::Wrapper::pack_from(by).checkpoint(channel, claim.clone()),
            RelayClaim::Events(claim) => relay::Wrapper::pack_from(by).deliver(channel, claim.clone(), messages.to_vec()),
            RelayClaim::Descent(claim) => relay::Wrapper::pack_from(by).register(claim.chain, "test".into(), claim.clone()),
        })
        .collect()
}

/// What `relay.deliver` answered in a posted transaction: for each
/// message it was given, in order, `relay::outcome`'s 0 (delivered now),
/// 1 (already delivered) or 2 (left out: the inbox is full).
pub fn outcomes(trace: &TransactionTrace) -> Vec<u8> {
    relay::outcome::of(trace)
}

/// CARRIES EVERY MESSAGE THAT CAN BE PROVEN from `from` to `to` on
/// `channel`, as a carrier does: asks `to` which numbers it lacks, fetches
/// the proofs from `from`, and posts each block's `checkpoint` (if `to`
/// lacks it) and `deliver` in one transaction, as `by`. Returns the
/// numbers delivered by this call: each is then in the inbox of the
/// service it is for, which takes it in an action of its own. A message
/// whose checkpoint block `from` has not produced yet, or whose service's
/// inbox is full, is left for a later call.
pub fn carry(from: &TestChain, to: &TestChain, channel: ChannelId, by: AccountNumber) -> Result<Vec<u64>, anyhow::Error> {
    let sent: u64 = from.query(relay::SERVICE, &format!("sent(toChain: \"{}\")", relay_core::hex(&to.id)))["sent"].as_str().unwrap().parse().unwrap();
    let lacking = to.query(relay::SERVICE, &format!("notDelivered(channel: \"{}\", below: \"{sent}\")", relay_core::hex(&channel)));
    let lacking: Vec<u64> = lacking["notDelivered"].as_array().unwrap().iter().map(|seq| seq.as_str().unwrap().parse().unwrap()).collect();
    let mut delivered = Vec::new();
    let (Some(first), Some(last)) = (lacking.first().copied(), lacking.last().copied()) else {
        return Ok(delivered);
    };
    for mut proven in from.messages(&to.id, first..last + 1) {
        // Only what `to` lacks: the claim and its paths, and the
        // messages, go together.
        let seq_of = |carried: &Carried| psio::from_pssz::<relay::Message>(&carried.message).unwrap().seq;
        if proven.messages.iter().all(|carried| !lacking.contains(&seq_of(carried))) {
            continue;
        }
        let (held, _) = to.channel_state(&channel);
        let chain = relay_core::hex(&from.id);
        let has = to.query(relay::SERVICE, &format!("hasCheckpoint(chain: \"{chain}\", number: {}, channel: \"{}\")", proven.checkpoint, relay_core::hex(&channel)))["hasCheckpoint"].as_bool().unwrap();
        let mut proofs = Vec::new();
        if !has {
            let (claim, proof) = from.checkpoint(proven.checkpoint, &held);
            proofs.push((RelayClaim::Checkpoint(claim), RelayProof::Checkpoint(proof)));
        }
        let seqs: Vec<u64> = proven.messages.iter().map(seq_of).collect();
        proofs.push((RelayClaim::Events(proven.claim.clone()), RelayProof::Events(proven.proof.clone())));
        let trace = to.post(&proofs, actions_for(channel, by, &proofs, &std::mem::take(&mut proven.messages)));
        let results = outcomes(&trace);
        trace.ok()?;
        delivered.extend(seqs.into_iter().zip(results).filter(|(_, result)| *result == relay::outcome::DELIVERED).map(|(seq, _)| seq));
    }
    Ok(delivered)
}
