//! FOR TESTS OF SERVICES THAT USE RELAY (gofractally/psibase#2448): real
//! messages between two tester chains in one test process.
//!
//! A receiving service cannot accept a message without a proof. So this
//! crate boots tester chains whose producer has a real key, moves them to
//! BFT, and gives a test what a carrier would fetch: after a real `send`
//! on one chain, the events' proof from that chain's `merkle+1` and the
//! checkpoint's proof, as the claims and proofs a transaction on the
//! other chain carries (`receivable`, `TestChain::post`). The test then
//! posts the receiving service's own action, which calls `relay.accept`.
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
//! // ... the receiving service on b declares the channel: relay.listen(a.id, on_b) ...
//! a.produce_to(a.checkpoint_after(a.head()));
//! let got = receivable(&a, &b, on_b, 0).unwrap();   // message 0's record and its claims and proofs
//! // (`body`: what your service sent; relay has only its hash.)
//! // The receiving service's own action, which calls relay.accept:
//! b.post(&got.proofs, vec![my_service::Wrapper::pack_from(ALICE).receive(on_b, got.checkpoint, got.events, got.record, body)]).ok()?;
//! ```
#![allow(non_snake_case)]

use futures::executor::block_on;
use k256::ecdsa::signature::hazmat::PrehashSigner;
use psibase::services::{merkle, producers};
use psibase::{
    account, AccountNumber, Action, BlockHeader, Chain, Checksum256, Claim, Consensus,
    ConsensusData, JointConsensus, PendingConsensus, SignedTransaction, StatusRow, Transaction,
    TransactionTrace,
};
#[allow(unused_imports)]
use psibase::{Push, ServiceWrapper};
use psio::pssz::BoundedList;
use relay::Record;
use relay_core::{
    block_signing_hash, channel_id, commit_signing_hash, key_services, message_key, settled,
    BlockConfirm, ChainId, ChannelId, CheckpointClaim, CheckpointProof, ClaimProof, DescentClaim,
    DescentProof, EventPath, EventsClaim, EventsProof, ProducerChange, ProducerConfirm, RelayClaim,
    RelayProof, Verifier,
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
        Key {
            secret: k256::ecdsa::SigningKey::from_slice(&[seed.max(1); 32]).unwrap(),
        }
    }

    /// The key a chain's producer ACCOUNT answers to, made from the same
    /// number as the chain's first block key and never equal to a block
    /// key (`new`, whatever its number).
    pub fn account(seed: u8) -> Key {
        let mut secret = [seed.max(1); 32];
        secret[0] = 0x5a;
        secret[31] = 0xa5;
        Key {
            secret: k256::ecdsa::SigningKey::from_slice(&secret).unwrap(),
        }
    }

    /// The public key: its DER SubjectPublicKeyInfo (compressed point).
    pub fn public(&self) -> Vec<u8> {
        let mut spki = vec![
            0x30, 0x36, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
            0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x22, 0x00,
        ];
        spki.extend_from_slice(
            self.secret
                .verifying_key()
                .to_encoded_point(true)
                .as_bytes(),
        );
        spki
    }

    /// The key AT REST, as it is handed to the boot: the public key with
    /// the account `verify-k1`, which says the key's type. No claim: the
    /// boot forms the claim, with the hash of the code it stores.
    pub fn at_rest(&self) -> psibase::ClaimKey {
        psibase::ClaimKey {
            service: account!("verify-k1"),
            rawData: self.public().into(),
        }
    }

    /// The key as a CLAIM ON `chain` (a block key in its consensus, a key
    /// a producer registers there, a transaction's claim): the public key
    /// under the hash of the code that chain's `verify-k1` holds, read
    /// from the chain. Two chains may name other code for the same key.
    pub fn claim(&self, chain: &Chain) -> Claim {
        chain.key_claim(&self.public())
    }

    /// The signature `verify-k1` accepts over a hash: 64 bytes, r then s,
    /// s in the low half.
    pub fn sign(&self, hash: &Checksum256) -> Vec<u8> {
        let signature: k256::ecdsa::Signature = self.secret.sign_prehash(&hash[..]).unwrap();
        signature
            .normalize_s()
            .unwrap_or(signature)
            .to_bytes()
            .to_vec()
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
    /// The block key the chain was booted with: its first producer's.
    /// It signs blocks and commits, and no transaction.
    pub key: Key,
    /// The key the producer's ACCOUNT answers to, and with it the chain's
    /// own accounts: the producers' authority is proven by the producers'
    /// accounts (gofractally/psibase#2536). The chain is booted as a
    /// production chain is (`ProducerAccount::HeldByNode`): the producer's
    /// account is on auth-delegate, owned by `fndrkey`, which is on
    /// auth-sig with this key.
    pub account_key: Key,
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
    pub messages: Vec<Record>,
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
        let account_key = Key::account(seed);
        let chain = Chain::new();
        let block_key = psibase::AnyPublicKey { key: key.at_rest() };
        let registry = Chain::test_registry();
        let mut names: Vec<String> = vec!["TestDefault".into(), "Merkle".into(), "Relay".into()];
        names.extend(packages.iter().map(|name| name.to_string()));
        let essential = psibase::EssentialServices::with_key(&Some(block_key.clone()));
        let mut services = block_on(psibase::PackageRegistry::resolve(
            &registry, &names, false, &essential,
        ))
        .unwrap();
        let (boot, later) = psibase::create_boot_transactions_as(
            &Some(block_key),
            psibase::ProducerAccount::HeldByNode(&psibase::AnyPublicKey {
                key: account_key.at_rest(),
            }),
            PRODUCER,
            false,
            psibase::TimePointSec::from_ticks(120),
            &mut services[..],
            &essential,
            4,
        )
        .unwrap();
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

        let id = chain
            .kv_get::<StatusRow, _>(StatusRow::DB, &psibase::status_key())
            .unwrap()
            .unwrap()
            .chainId;
        let this = TestChain {
            chain,
            key,
            account_key,
            id,
            later: Default::default(),
        };
        // A short range, so that a test reaches a checkpoint in a few
        // blocks.
        this.as_producers(vec![merkle::Wrapper::pack().setRange(RANGE)])
            .ok()
            .unwrap();
        // Every chain begins crash-tolerant. A chain is proven to another
        // only under BFT: one producer suffices.
        // One change of consensus at a time: whatever the boot announced
        // has ended before the next is asked for.
        this.settle();
        // The producers decide their own set and its form
        // (gofractally/psibase#2484): the one producer in force decides
        // alone, and keeps its seat with the key in force.
        let bft = producers::Change::Set {
            bft: true,
            producers: BoundedList(vec![PRODUCER]),
        };
        this.as_producers(vec![producers::Wrapper::pack_from(PRODUCER).propose(bft)])
            .ok()
            .unwrap();
        this.settle();
        let consensus = this.status().consensus;
        assert!(
            consensus.next.is_none()
                && matches!(consensus.current.data, ConsensusData::BftConsensus(_)),
            "the chain did not settle on BFT"
        );
        this
    }

    /// A CHANGE OF PRODUCERS: the chain's one producer takes the key made
    /// from `seed`, and blocks are finished until the change has ended.
    /// The consensus in force is then another, so a registration made
    /// after it is ANOTHER CHANNEL than one made before it; a channel
    /// held from before follows the change with its next checkpoint.
    pub fn change_producers(&self, seed: u8) {
        self.begin_change(seed);
        self.chain.start_block();
        self.settle();
        let consensus = self.status().consensus;
        assert!(
            consensus.next.is_none()
                && consensus.current.data.producers()[0].auth == Key::new(seed).claim(&self.chain),
            "the change of producers did not end"
        );
    }

    /// BEGINS a change of the producer's key and leaves it pending, with
    /// the block of the change still open: what is pushed next is in a
    /// block that two sets of producers must commit. `settle` ends it.
    pub fn begin_change(&self, seed: u8) {
        self.settle();
        self.later.borrow_mut().push(seed);
        // A producer's key is one it has registered with a proof that it
        // holds it (gofractally/psibase#2484): the key's signature of the
        // digest made for the account and the claim, as a node answers
        // `psibase prove-key`. A producer in force then takes the key it
        // registered, alone (`takeKey`: once a day at most, so a test
        // chain's producer changes its key once unless the test moves
        // the chain's time on by a day).
        let key = Key::new(seed);
        let claim = key.claim(&self.chain);
        let proof = key.sign(&psibase::candidate_key_digest(PRODUCER, &claim));
        self.as_producers(vec![producers::Wrapper::pack_from(PRODUCER).regCandidate(
            "https://prod.example".into(),
            claim,
            proof.into(),
        )])
        .ok()
        .unwrap();
        self.as_producers_in_block(vec![producers::Wrapper::pack_from(PRODUCER).takeKey()])
            .ok()
            .unwrap();
    }

    /// A producer's signature over a hash, with the key its claim holds:
    /// a key signs the same bytes whatever code the claim names.
    fn sign_as(&self, auth: &Claim, hash: &Checksum256) -> Vec<u8> {
        if auth.rawData[..] == self.key.public()[..] {
            return self.key.sign(hash);
        }
        let later = self.later.borrow();
        let seed = later
            .iter()
            .find(|seed| auth.rawData[..] == Key::new(**seed).public()[..])
            .expect("a producer's key this test chain was not given");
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
        self.chain
            .kv_get::<StatusRow, _>(StatusRow::DB, &psibase::status_key())
            .unwrap()
            .unwrap()
    }

    /// The number of the last finished block.
    pub fn head(&self) -> u32 {
        self.status().head.map_or(0, |head| head.header.blockNum)
    }

    /// A finished block's header.
    pub fn header(&self, number: u32) -> BlockHeader {
        let header = self
            .chain
            .block_header(number)
            .unwrap_or_else(|| panic!("the chain has no block {number}"));
        BlockHeader {
            authCode: None,
            ..header
        }
    }

    /// A header's bytes as its block id is the hash of: what the tester
    /// gives for the block (`Chain::block_header_hashed`). Never packed
    /// here.
    pub fn header_bytes(&self, number: u32) -> Vec<u8> {
        self.chain
            .block_header_hashed(number)
            .unwrap_or_else(|| panic!("the chain has no block {number}"))
    }

    pub fn block_id(&self, number: u32) -> Checksum256 {
        psibase::packed_header_block_id(&self.header_bytes(number)).unwrap()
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
        let mut current = self
            .header(2)
            .newConsensus
            .expect("the first block names the first producers");
        let mut changes = Vec::new();
        let mut number = 3;
        while number <= head {
            let Some(to) = self.header(number).newConsensus else {
                number += 1;
                continue;
            };
            let mut ended = number;
            while ended <= head && self.header(ended).commitNum < number {
                ended += 1;
            }
            if ended > head {
                // Still pending at the head: it has no end yet.
                changes.push(Change {
                    started: number,
                    ended: u32::MAX,
                    from: current,
                    to,
                });
                break;
            }
            changes.push(Change {
                started: number,
                ended,
                from: current,
                to: to.clone(),
            });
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
                joint = Some(JointConsensus {
                    current: change.from.clone(),
                    next: Some(PendingConsensus {
                        consensus: change.to.clone(),
                        blockNum: change.started,
                    }),
                });
            }
            if number > change.ended {
                current = change.to.clone();
            }
        }
        let joint = joint.unwrap_or(JointConsensus {
            current,
            next: None,
        });
        assert_eq!(
            psibase::sha256(&psio::to_pssz(&joint)),
            self.header(number).consensusState,
            "block {number} names another consensus than its headers give"
        );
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
                .map(|producer| ProducerConfirm {
                    producer: producer.name,
                    signature: self.sign_as(
                        &producer.auth,
                        &commit_signing_hash(&id, producer.name, &producer.auth),
                    ),
                })
                .collect()
        };
        BlockConfirm {
            blockNum: number,
            commits: commits(&joint.current),
            nextCommits: joint.next.as_ref().map(|next| commits(&next.consensus)),
            aggregate: None,
            nextAggregate: None,
        }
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
                signature: Some(
                    self.key
                        .sign(&block_signing_hash(&self.block_id(change.ended))),
                ),
                finality: None,
            },
            ConsensusData::BftConsensus(_) => ProducerChange {
                started: self.header_bytes(change.started),
                committed: ended.clone(),
                ended,
                confirm: Some(self.confirm(change.ended)),
                signature: None,
                finality: None,
            },
        }
    }

    /// THAT THIS CHAIN'S PRODUCERS DESCEND FROM ITS CHAIN ID: what
    /// registering it on another chain carries.
    pub fn descent(&self) -> (DescentClaim, DescentProof) {
        let changes = self.changes();
        let last = changes.last().map_or_else(
            || self.header(2).newConsensus.unwrap(),
            |change| change.to.clone(),
        );
        let claim = DescentClaim {
            chain: self.id,
            consensus: settled(&last),
            changes: changes.len() as u32,
            anyOneProducer: matches!(last.data, ConsensusData::CftConsensus(_)),
            verifiers: key_services(&last)
                .unwrap()
                .into_iter()
                .map(|(service, codeHash)| Verifier { service, codeHash })
                .collect(),
        };
        let proof = DescentProof {
            first: self.header_bytes(2),
            changes: changes
                .iter()
                .map(|change| self.change_proof(change))
                .collect(),
        };
        (claim, proof)
    }

    /// The changes after the consensus `held`, up to the one in office at
    /// block `at` (whose settled consensus is `to`), and the consensus
    /// they start from.
    fn following<'a>(
        all: &'a [Change],
        held: &Checksum256,
        to: &Checksum256,
        at: u32,
    ) -> (Vec<&'a Change>, Option<Vec<u8>>) {
        let mut following: Vec<&Change> = Vec::new();
        let mut from = None;
        if held != to {
            let mut seen = false;
            for change in all {
                if settled(&change.from) == *held {
                    seen = true;
                    from = Some(psio::to_pssz(&JointConsensus {
                        current: change.from.clone(),
                        next: None,
                    }));
                }
                if seen && change.ended < at {
                    following.push(change);
                }
            }
            assert!(seen, "the consensus held is not one this chain had");
        }
        (following, from)
    }

    /// THE CLAIM AND PROOF THAT ONE BLOCK IS FINAL AND WHAT EVENT ROOT IT
    /// CARRIES (`RECENT-PROOF.md`), for a chain that holds the consensus
    /// `held` for this one. `confirmed`: the block whose commits are
    /// given, `number` itself or a later one; the headers between are in
    /// the proof.
    pub fn block(
        &self,
        number: u32,
        confirmed: u32,
        held: &Checksum256,
    ) -> (CheckpointClaim, relay_core::BlockProof) {
        assert!(confirmed >= number);
        let joint = self.consensus_at(confirmed);
        let to = settled(&joint.current);
        let all = self.changes();
        let (following, from) = Self::following(&all, held, &to, confirmed);
        let claim = CheckpointClaim {
            chain: self.id,
            fromConsensus: *held,
            toConsensus: to,
            changes: following.len() as u32,
            checkpoint: number,
            rangeRoot: self.header(number).eventMerkleRoot,
        };
        let proof = relay_core::BlockProof {
            changes: following
                .iter()
                .map(|change| self.change_proof(change))
                .collect(),
            consensus: psio::to_pssz(&joint),
            headers: (number..=confirmed)
                .map(|block| self.header_bytes(block))
                .collect(),
            confirm: self.confirm(confirmed),
            from: if following.is_empty() { None } else { from },
        };
        (claim, proof)
    }

    /// THE CLAIM AND PROOF OF A CHECKPOINT, for a chain that holds the
    /// consensus `held` for this one: the changes of producers since, the
    /// checkpoint block's header and its commits, and the range-root
    /// leaf's place.
    pub fn checkpoint(
        &self,
        number: u32,
        held: &Checksum256,
    ) -> (CheckpointClaim, CheckpointProof) {
        let joint = self.consensus_at(number);
        let to = settled(&joint.current);
        let all = self.changes();
        let (following, from) = Self::following(&all, held, &to, number);
        // The range-root leaf: the first leaf of the checkpoint block.
        let key = relay_core::hex(&merkle_core::range::range_root_key(number));
        let reply = self.query(
            merkle::SERVICE,
            &format!("proofAt(emitter: \"merkle\", key: \"{key}\", block: {number}, event: 0)"),
        );
        let receipt = merkle_core::Receipt::from_json(
            reply["proofAt"]
                .as_str()
                .unwrap_or_else(|| panic!("checkpoint {number} has no range root: {reply}")),
        )
        .unwrap();
        let range_root: Checksum256 = relay_core::unhex32(&receipt.leaf.value).unwrap();
        let siblings: Vec<Checksum256> = receipt
            .path
            .iter()
            .map(|hash| relay_core::unhex32(hash).unwrap())
            .collect();
        let header = self.header(number);
        let claim = CheckpointClaim {
            chain: self.id,
            fromConsensus: *held,
            toConsensus: to,
            changes: following.len() as u32,
            checkpoint: number,
            rangeRoot: range_root,
        };
        let proof = CheckpointProof {
            changes: following
                .iter()
                .map(|change| self.change_proof(change))
                .collect(),
            consensus: psio::to_pssz(&joint),
            headers: vec![self.header_bytes(number)],
            confirm: self.confirm(number),
            partitionRoots: vec![header.eventMerkleRoot],
            path: EventPath {
                event: receipt.event as u16,
                partition: 0,
                count: receipt.count,
                siblings,
            },
            from: if following.is_empty() { None } else { from },
        };
        (claim, proof)
    }

    /// A query of a service's GraphQL, as anyone may ask it.
    pub fn query(&self, service: AccountNumber, query: &str) -> serde_json::Value {
        let reply: serde_json::Value = self
            .chain
            .graphql(service, &format!("query {{ {query} }}"))
            .unwrap();
        assert!(reply["errors"].is_null(), "{query}: {reply}");
        reply["data"].clone()
    }

    /// The messages numbered `seqs` from this chain to `to`, proven to
    /// their checkpoints: what `merkle+1`'s `proofs` gives a carrier.
    /// Messages whose checkpoint has not been produced are left out.
    pub fn messages(&self, to: &ChainId, seqs: std::ops::Range<u64>) -> Vec<Proven> {
        let keys: Vec<String> = seqs
            .map(|seq| format!("\"{}\"", relay_core::hex(&message_key(to, seq))))
            .collect();
        // A tester chain keeps none of a node's records of commits, so its
        // merkle+1 is asked for the events' proofs only: every checkpoint
        // is named as held, and this crate makes the checkpoints' proofs.
        let mut held: Vec<String> = Vec::new();
        for key in &keys {
            let names = self.query(
                merkle::SERVICE,
                &format!("events(emitter: \"relay\", key: {key}) {{ block }}"),
            );
            if let Some(block) = names["events"]
                .as_array()
                .and_then(|names| names.last())
                .and_then(|name| name["block"].as_u64())
            {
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
                let RelayClaim::Events(claim) =
                    psio::from_pssz::<RelayClaim>(&unhex(&proven["claim"])).unwrap()
                else {
                    panic!("not an events claim")
                };
                let RelayProof::Events(proof) =
                    psio::from_pssz::<RelayProof>(&unhex(&proven["proof"])).unwrap()
                else {
                    panic!("not an events proof")
                };
                let messages = proven["keys"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|key| {
                        psio::from_pssz::<Record>(&unhex(
                            &found.iter().find(|event| event["key"] == *key).unwrap()["value"],
                        ))
                        .unwrap()
                    })
                    .collect();
                Proven {
                    block: proven["block"].as_u64().unwrap() as u32,
                    checkpoint: proven["checkpoint"].as_u64().unwrap() as u32,
                    claim,
                    proof,
                    messages,
                }
            })
            .collect()
    }

    /// The messages numbered `seqs` from this chain to `to`, each proven
    /// to ITS OWN BLOCK's event root: what `merkle+1`'s `blockProofs`
    /// gives a carrier. `checkpoint` of each is its block.
    pub fn block_messages(&self, to: &ChainId, seqs: std::ops::Range<u64>) -> Vec<Proven> {
        let keys: Vec<String> = seqs
            .map(|seq| format!("\"{}\"", relay_core::hex(&message_key(to, seq))))
            .collect();
        // As `messages`: every block is named as held, and this crate
        // makes the blocks' proofs.
        let mut held: Vec<String> = Vec::new();
        for key in &keys {
            let names = self.query(
                merkle::SERVICE,
                &format!("events(emitter: \"relay\", key: {key}) {{ block }}"),
            );
            if let Some(block) = names["events"]
                .as_array()
                .and_then(|names| names.last())
                .and_then(|name| name["block"].as_u64())
            {
                held.push(block.to_string());
            }
        }
        let reply = self.query(
            merkle::SERVICE,
            &format!(
                "blockProofs(relay: \"relay\", keys: [{}], changesKnown: 0, blocksHeld: [{}]) {{ found {{ key value }} proven {{ block checkpoint keys claim proof }} waiting {{ key why checkpoint }} }}",
                keys.join(", "),
                held.join(", ")
            ),
        );
        let found = reply["blockProofs"]["found"].as_array().unwrap().clone();
        reply["blockProofs"]["proven"]
            .as_array()
            .unwrap()
            .iter()
            .map(|proven| {
                let RelayClaim::BlockEvents(claim) =
                    psio::from_pssz::<RelayClaim>(&unhex(&proven["claim"])).unwrap()
                else {
                    panic!("not a claim of one block's events")
                };
                let RelayProof::Events(proof) =
                    psio::from_pssz::<RelayProof>(&unhex(&proven["proof"])).unwrap()
                else {
                    panic!("not an events proof")
                };
                let messages = proven["keys"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|key| {
                        psio::from_pssz::<Record>(&unhex(
                            &found.iter().find(|event| event["key"] == *key).unwrap()["value"],
                        ))
                        .unwrap()
                    })
                    .collect();
                Proven {
                    block: proven["block"].as_u64().unwrap() as u32,
                    checkpoint: proven["checkpoint"].as_u64().unwrap() as u32,
                    claim,
                    proof,
                    messages,
                }
            })
            .collect()
    }

    /// PUSHES A TRANSACTION SIGNED BY THE CHAIN'S PRODUCER'S ACCOUNT: what
    /// an act of the chain's own accounts needs (`merkle`, `producers`,
    /// and `producers+3` for `relay.endorse`), since those accounts answer
    /// to the producers' accounts, and the producer's account has a key.
    /// (Its block key signs no transaction, and a change of the producer's
    /// block key changes nothing here.) The actions name their senders.
    pub fn as_producers(&self, actions: Vec<Action>) -> TransactionTrace {
        let trace = self.as_producers_in_block(actions);
        self.chain.start_block();
        trace
    }

    /// The same, leaving the block open.
    pub fn as_producers_in_block(&self, actions: Vec<Action>) -> TransactionTrace {
        self.push_signed(actions, &[&self.account_key])
    }

    /// Pushes a transaction with the signatures of `keys` and no other
    /// (none: an unsigned one), leaving the block open. Each claim names
    /// the code that checks its key by the id of that code, read from the
    /// chain: never the checker account's number (an account's key is
    /// stored with that id, and a claim counts for it by that id alone).
    pub fn push_signed(&self, actions: Vec<Action>, keys: &[&Key]) -> TransactionTrace {
        let mut trx = Transaction {
            tapos: Default::default(),
            actions,
            claims: keys
                .iter()
                .map(|key| self.chain.key_claim(&key.public()))
                .collect(),
        };
        self.chain.fill_tapos(&mut trx, 2);
        // (A claim names code by its hash here, and no need goes by a hash:
        // the budget is for the verifier of each key's type.)
        let verifiers: Vec<_> = keys
            .iter()
            .map(|key| psibase::verifier_for(&key.public()).unwrap())
            .collect();
        trx.tapos.claimBudget = self.chain.signature_budget(&verifiers);
        let packed = psio::to_pssz(&trx);
        // The keys sign for the block the header names (the head), by its
        // whole id (gofractally/psibase#3275)
        let hash = self.chain.signed_hash(&packed);
        self.chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::unchecked(packed),
            proofs: keys.iter().map(|key| key.sign(&hash).into()).collect(),
            subjectiveData: None,
        })
    }

    /// Creates an account that accepts any sender (it signs nothing), as
    /// `psibase::Chain::new_account` does on a chain whose producer has no
    /// key: here creating an account is an act of the chain's own.
    pub fn new_account(&self, account: AccountNumber) -> Result<(), anyhow::Error> {
        use psibase::services::accounts;
        self.as_producers(vec![accounts::Wrapper::pack().newAccount(
            account,
            account!("auth-any"),
            accounts::NewAccountMode::KeepExisting,
        )])
        .ok()?;
        Ok(())
    }

    /// THE BUDGET A TRANSACTION OF `claims` RELAY CLAIMS STATES: what the
    /// relay's carrier states for the proofs it carries, through the same
    /// function (`SigningHead::signature_budget`, which is behind the
    /// `hash_tapos_for` the carrier calls): the one figure for each claim,
    /// under this chain's pair. No check by `verify-rly` is measured, so
    /// nothing here says the figure covers one.
    fn carried_budget(&self, claims: usize) -> u16 {
        self.chain
            .signing_head()
            .expect("the chain has no block yet for a transaction to name")
            .signature_budget(claims)
            .expect("the chain's limit does not cover the figure for each claim")
    }

    /// PUSHES A TRANSACTION WITH THESE CLAIMS AND CLAIM PROOFS AS THEY
    /// ARE: for a test that gives a claim or a proof relay's carriers
    /// never would.
    pub fn post_raw(
        &self,
        claims: Vec<Claim>,
        proofs: Vec<Vec<u8>>,
        actions: Vec<Action>,
    ) -> TransactionTrace {
        let mut trx = Transaction {
            tapos: Default::default(),
            actions,
            claims,
        };
        self.chain.fill_tapos(&mut trx, 2);
        trx.tapos.claimBudget = self.carried_budget(trx.claims.len());
        let trace = self.chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: proofs.into_iter().map(Into::into).collect(),
            subjectiveData: None,
        });
        self.chain.start_block();
        trace
    }

    /// THE CLAIMS OF A TRANSACTION THAT CARRIES RELAY PROOFS: each relay
    /// claim's digest under the hash of the code the account `verify-rly`
    /// holds on THIS chain, read here as a signer reads a key's checker.
    pub fn relay_claims(&self, proofs: &[(RelayClaim, RelayProof)]) -> Vec<Claim> {
        let checker = self.relay_checker();
        proofs
            .iter()
            .map(|(claim, _)| claim.to_claim(&checker))
            .collect()
    }

    /// The hash of the code the account `verify-rly` holds on this chain.
    pub fn relay_checker(&self) -> Checksum256 {
        self.chain
            .code_hash_of(relay_core::VERIFY_RELAY)
            .expect("the account `verify-rly` holds no code on this chain")
    }

    /// PUSHES A TRANSACTION THAT CARRIES RELAY PROOFS: each claim's digest
    /// goes in the transaction's claims, and the claim with its proof
    /// beside it, exactly where a signature goes. The actions carry the
    /// claims as arguments (`actions_for`). The trace says whether it was
    /// accepted.
    pub fn post(
        &self,
        proofs: &[(RelayClaim, RelayProof)],
        actions: Vec<Action>,
    ) -> TransactionTrace {
        let mut trx = Transaction {
            tapos: Default::default(),
            actions,
            claims: self.relay_claims(proofs),
        };
        self.chain.fill_tapos(&mut trx, 2);
        trx.tapos.claimBudget = self.carried_budget(trx.claims.len());
        let trace = self.chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: proofs
                .iter()
                .map(|(claim, proof)| ClaimProof::pack(claim, proof).into())
                .collect(),
            subjectiveData: None,
        });
        self.chain.start_block();
        trace
    }

    /// The same, leaving the block open: for a test that puts two
    /// transactions in one block (with `chain.set_auto_block_start(false)`).
    pub fn post_in_block(
        &self,
        proofs: &[(RelayClaim, RelayProof)],
        actions: Vec<Action>,
    ) -> TransactionTrace {
        let mut trx = Transaction {
            tapos: Default::default(),
            actions,
            claims: self.relay_claims(proofs),
        };
        self.chain.fill_tapos(&mut trx, 2);
        trx.tapos.claimBudget = self.carried_budget(trx.claims.len());
        self.chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: proofs
                .iter()
                .map(|(claim, proof)| ClaimProof::pack(claim, proof).into())
                .collect(),
            subjectiveData: None,
        })
    }

    /// The channel this chain holds for `of`, as its relay's query says.
    pub fn channel_of(&self, of: &ChainId) -> Option<ChannelId> {
        let reply = self.query(relay::SERVICE, "chains { channel chain }");
        reply["chains"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| unhex(&row["chain"]) == of.to_vec())
            .map(|row| unhex(&row["channel"]).try_into().unwrap())
    }

    /// The consensus this chain's relay holds for a channel.
    pub fn consensus_held(&self, channel: &ChannelId) -> Checksum256 {
        let reply = self.query(relay::SERVICE, "chains { channel consensus }");
        let row = reply["chains"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| unhex(&row["channel"]) == channel.to_vec())
            .expect("no such channel")
            .clone();
        unhex(&row["consensus"]).try_into().unwrap()
    }

    /// THIS CHAIN'S BLOCK TIME, in seconds since 1970: the time of the
    /// block now open, which is what an action pushed next reads. The
    /// clock by which this chain's relay accepts or voids a message.
    pub fn now(&self) -> i64 {
        psibase::seconds_of(self.status().current.time).ticks()
    }

    /// MOVES THE CHAIN'S CLOCK: finishes the open block and opens one at
    /// `time` (seconds since 1970, later than now). What is pushed next
    /// runs at exactly that time.
    pub fn at(&self, time: i64) {
        assert!(time > self.now(), "a chain's clock only goes forward");
        self.chain
            .start_block_at(psibase::BlockTime::from_ticks(u32::try_from(time).unwrap()));
        assert_eq!(self.now(), time);
    }
}

/// REGISTERS `of` ON `on`: `on` then accepts messages proven from `of`.
/// The transaction carries the proof that `of`'s producers descend from
/// its chain id.
pub fn register(
    on: &TestChain,
    of: &TestChain,
    by: AccountNumber,
) -> Result<ChannelId, anyhow::Error> {
    let (claim, proof) = of.descent();
    let action = relay::Wrapper::pack_from(by).register(of.id, claim.clone());
    let channel = channel_id(&of.id, &claim.consensus);
    on.post(
        &[(RelayClaim::Descent(claim), RelayProof::Descent(proof))],
        vec![action],
    )
    .ok()?;
    Ok(channel)
}

/// ONE MESSAGE'S RECORD AS A RECEIVING SERVICE'S ACTION TAKES IT, with
/// what the transaction carries for it.
#[derive(Debug, Clone)]
pub struct Receivable {
    /// The claims with their proofs, for `TestChain::post`: the
    /// checkpoint's, if the receiving chain does not hold its range root
    /// on the channel, and the events'.
    pub proofs: Vec<(RelayClaim, RelayProof)>,
    /// The checkpoint claim, when it is among `proofs`.
    pub checkpoint: Option<CheckpointClaim>,
    pub events: EventsClaim,
    /// The message's record. Its body is the sending service's to give.
    pub record: Record,
}

/// MESSAGE `seq` FROM `from` TO `to`, PROVEN for `to`'s `channel`: what a
/// carrier fetches. `None`: `from` has not sent it, or has not yet
/// produced the checkpoint block after it
/// (`from.produce_to(from.checkpoint_after(block))`).
pub fn receivable(
    from: &TestChain,
    to: &TestChain,
    channel: ChannelId,
    seq: u64,
) -> Option<Receivable> {
    let proven = from.messages(&to.id, seq..seq + 1).pop()?;
    let record = proven
        .messages
        .iter()
        .find(|record| record.seq == seq)?
        .clone();
    let has = to.query(
        relay::SERVICE,
        &format!(
            "hasCheckpoint(chain: \"{}\", number: {}, channel: \"{}\")",
            relay_core::hex(&from.id[..]),
            proven.checkpoint,
            relay_core::hex(&channel[..])
        ),
    )["hasCheckpoint"]
        .as_bool()
        .unwrap();
    let mut proofs = Vec::new();
    let mut checkpoint = None;
    if !has {
        let (claim, proof) = from.checkpoint(proven.checkpoint, &to.consensus_held(&channel));
        checkpoint = Some(claim.clone());
        proofs.push((RelayClaim::Checkpoint(claim), RelayProof::Checkpoint(proof)));
    }
    proofs.push((
        RelayClaim::Events(proven.claim.clone()),
        RelayProof::Events(proven.proof),
    ));
    Some(Receivable {
        proofs,
        checkpoint,
        events: proven.claim,
        record,
    })
}

/// MESSAGE `seq` FROM `from` TO `to`, PROVEN BY ITS OWN BLOCK for `to`'s
/// `channel` (`RECENT-PROOF.md`): no checkpoint is waited for. The
/// commits given are of the block `after` blocks later (0: its own).
/// `None`: `from` has not sent it, or has not produced that block.
pub fn receivable_by_block(
    from: &TestChain,
    to: &TestChain,
    channel: ChannelId,
    seq: u64,
    after: u32,
) -> Option<Receivable> {
    let proven = from.block_messages(&to.id, seq..seq + 1).pop()?;
    let record = proven
        .messages
        .iter()
        .find(|record| record.seq == seq)?
        .clone();
    if from.head() < proven.block + after {
        return None;
    }
    let has = to.query(
        relay::SERVICE,
        &format!(
            "hasBlockRoot(chain: \"{}\", number: {}, channel: \"{}\")",
            relay_core::hex(&from.id[..]),
            proven.block,
            relay_core::hex(&channel[..])
        ),
    )["hasBlockRoot"]
        .as_bool()
        .unwrap();
    let mut proofs = Vec::new();
    let mut checkpoint = None;
    if !has {
        let (claim, proof) = from.block(
            proven.block,
            proven.block + after,
            &to.consensus_held(&channel),
        );
        checkpoint = Some(claim.clone());
        proofs.push((RelayClaim::Block(claim), RelayProof::Block(proof)));
    }
    proofs.push((
        RelayClaim::BlockEvents(proven.claim.clone()),
        RelayProof::Events(proven.proof),
    ));
    Some(Receivable {
        proofs,
        checkpoint,
        events: proven.claim,
        record,
    })
}

/// WHAT A CHAIN CALLS ITSELF, PROVEN for another chain's channel: the
/// latest name event of its Branding service, with what a transaction
/// that calls `relay.setName` carries.
#[derive(Debug, Clone)]
pub struct NameProof {
    /// The claims with their proofs, for `TestChain::post`: the
    /// checkpoint's, if the receiving chain does not hold it, and the
    /// events'.
    pub proofs: Vec<(RelayClaim, RelayProof)>,
    pub checkpoint: Option<CheckpointClaim>,
    pub events: EventsClaim,
    pub event: relay_core::NameEvent,
}

/// The latest name event `from`'s `emitter` put under the key `name`
/// (its Branding service's, for `emitter` = `branding`), proven for
/// `to`'s `channel`. `None`: there is none, or the checkpoint block after
/// it is not produced yet.
pub fn name_proof_of(
    from: &TestChain,
    to: &TestChain,
    channel: ChannelId,
    emitter: AccountNumber,
) -> Option<NameProof> {
    let key = relay_core::hex(relay_core::NAME_KEY);
    let names = from.query(
        merkle::SERVICE,
        &format!("events(emitter: \"{emitter}\", key: \"{key}\") {{ block }}"),
    );
    let block = names["events"]
        .as_array()
        .and_then(|names| names.last())
        .and_then(|name| name["block"].as_u64())? as u32;
    let checkpoint = from.checkpoint_after(block);
    if from.head() < checkpoint {
        return None;
    }
    let reply = from.query(
        merkle::SERVICE,
        &format!("proofs(relay: \"{emitter}\", keys: [\"{key}\"], changesKnown: 0, checkpointsHeld: [{checkpoint}]) {{ found {{ key value }} proven {{ checkpoint claim proof }} }}"),
    );
    let found = reply["proofs"]["found"].as_array()?.first()?.clone();
    let proven = reply["proofs"]["proven"].as_array()?.first()?.clone();
    let event: relay_core::NameEvent = psio::from_pssz(&unhex(&found["value"])).ok()?;
    let RelayClaim::Events(events) =
        psio::from_pssz::<RelayClaim>(&unhex(&proven["claim"])).unwrap()
    else {
        panic!("not an events claim")
    };
    let RelayProof::Events(proof) =
        psio::from_pssz::<RelayProof>(&unhex(&proven["proof"])).unwrap()
    else {
        panic!("not an events proof")
    };
    let has = to.query(
        relay::SERVICE,
        &format!(
            "hasCheckpoint(chain: \"{}\", number: {}, channel: \"{}\")",
            relay_core::hex(&from.id[..]),
            events.checkpoint,
            relay_core::hex(&channel[..])
        ),
    )["hasCheckpoint"]
        .as_bool()
        .unwrap();
    let mut proofs = Vec::new();
    let mut claim_of_checkpoint = None;
    if !has {
        let (claim, proof) = from.checkpoint(events.checkpoint, &to.consensus_held(&channel));
        claim_of_checkpoint = Some(claim.clone());
        proofs.push((RelayClaim::Checkpoint(claim), RelayProof::Checkpoint(proof)));
    }
    proofs.push((
        RelayClaim::Events(events.clone()),
        RelayProof::Events(proof),
    ));
    Some(NameProof {
        proofs,
        checkpoint: claim_of_checkpoint,
        events,
        event,
    })
}

/// The same for the chain's Branding service: what it calls itself.
pub fn name_proof(from: &TestChain, to: &TestChain, channel: ChannelId) -> Option<NameProof> {
    name_proof_of(from, to, channel, relay_core::BRANDING)
}
