//! TESTS of what a daemon takes as the proof of a request.
//!
//! The chain here is made by hand, as the relay's own tests make theirs:
//! real headers, each naming the one before; producers with real keys;
//! their block signatures and commits made over the bytes a node signs.
//! Blocks 2 to 17. Block 2: the first producers, crash-tolerant. Block 5
//! starts and ends the change to four producers under BFT. Block 9 starts
//! the change of one of them for another; it ends at block 11. Requests
//! are said in blocks 3, 7, 10 and 14; block 15 holds three leaves that
//! are not a request.

use super::*;
use psibase::{
    account, BftConsensus, BlockHeader, BlockHeaderAuthAccount, CftConsensus, Claim, Consensus,
    ConsensusData, JointConsensus, PendingConsensus, Producer,
};
use relay_core::{
    bft_threshold, block_signing_hash, commit_signing_hash, AggregateConfirm, BlockConfirm,
    ProducerChange, ProducerConfirm,
};
use std::collections::BTreeMap;

/// The kind of a producer's key: one of the two a daemon verifies, one it
/// does not (its verify service is `verify-384`), or none: a producer of
/// a chain started with no block key, which signs nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Curve {
    K1,
    R1,
    Unread,
    NoKey,
}

// AlgorithmIdentifier { id-ecPublicKey, namedCurve }, as psibase's
// `verifier.rs` has them.
const K1_ALGORITHM: [u8; 18] = [
    0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04,
    0x00, 0x0a,
];
const R1_ALGORITHM: [u8; 21] = [
    0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48,
    0xce, 0x3d, 0x03, 0x01, 0x07,
];

fn spki(algorithm: &[u8], point: &[u8]) -> Vec<u8> {
    let mut out = vec![0x30, (algorithm.len() + 3 + point.len()) as u8];
    out.extend_from_slice(algorithm);
    out.extend_from_slice(&[0x03, (point.len() + 1) as u8, 0x00]);
    out.extend_from_slice(point);
    out
}

fn k1(seed: u8) -> k256::ecdsa::SigningKey {
    k256::ecdsa::SigningKey::from_slice(&[seed; 32]).unwrap()
}

fn r1(seed: u8) -> p256::ecdsa::SigningKey {
    p256::ecdsa::SigningKey::from_slice(&[seed; 32]).unwrap()
}

/// A key as a producer's claim: its verify service and its public key.
fn claim(curve: Curve, seed: u8) -> Claim {
    match curve {
        Curve::K1 => Claim {
            service: psibase::VERIFY_K1,
            rawData: spki(
                &K1_ALGORITHM,
                k1(seed).verifying_key().to_encoded_point(true).as_bytes(),
            )
            .into(),
        },
        Curve::R1 => Claim {
            service: psibase::VERIFY_R1,
            rawData: spki(
                &R1_ALGORITHM,
                r1(seed).verifying_key().to_encoded_point(true).as_bytes(),
            )
            .into(),
        },
        Curve::Unread => Claim {
            service: psibase::VERIFY_384,
            rawData: vec![seed; 72].into(),
        },
        Curve::NoKey => Claim {
            service: AccountNumber::default(),
            rawData: Vec::new().into(),
        },
    }
}

/// The signature the key's verify service accepts over a hash: 64 bytes,
/// r then s, s in the low half.
fn sign(curve: Curve, seed: u8, hash: &Checksum256) -> Vec<u8> {
    use k256::ecdsa::signature::hazmat::PrehashSigner;
    match curve {
        Curve::K1 => {
            let signature: k256::ecdsa::Signature = k1(seed).sign_prehash(hash).unwrap();
            signature
                .normalize_s()
                .unwrap_or(signature)
                .to_bytes()
                .to_vec()
        }
        Curve::R1 => {
            let signature: p256::ecdsa::Signature = r1(seed).sign_prehash(hash).unwrap();
            signature
                .normalize_s()
                .unwrap_or(signature)
                .to_bytes()
                .to_vec()
        }
        Curve::Unread => vec![seed; 96],
        Curve::NoKey => Vec::new(),
    }
}

/// A producer: its account, and the key it signs with.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Who {
    name: AccountNumber,
    curve: Curve,
    seed: u8,
}

pub(crate) fn who(name: &str, curve: Curve, seed: u8) -> Who {
    Who {
        name: AccountNumber::from_exact(name).unwrap(),
        curve,
        seed,
    }
}

/// A set of producers as a consensus. `k1_code`: the code the consensus
/// names for `verify-k1`.
fn set(bft: bool, members: &[Who], k1_code: u8) -> Consensus {
    let mut producers: Vec<Producer> = members
        .iter()
        .map(|who| Producer {
            name: who.name,
            auth: claim(who.curve, who.seed),
            finality: None,
        })
        .collect();
    producers.sort_by_key(|producer| producer.name.value);
    let service = |name: AccountNumber, code: u8| BlockHeaderAuthAccount {
        codeNum: name,
        codeHash: [code; 32],
        vmType: 0,
        vmVersion: 0,
    };
    Consensus {
        data: if bft {
            ConsensusData::BftConsensus(BftConsensus { producers })
        } else {
            ConsensusData::CftConsensus(CftConsensus { producers })
        },
        services: vec![
            service(psibase::VERIFY_K1, k1_code),
            service(psibase::VERIFY_R1, 0x22),
            service(psibase::VERIFY_384, 0x33),
        ],
        ..Default::default()
    }
}

/// The request with this id, as the signing service says it.
fn record(id: u64) -> Requested {
    Requested {
        id,
        key: 3,
        provider: account!("alice").value,
        path: psio::pssz::BoundedList(vec![0, id as u32]),
        digest: [id as u8; 32],
        public_key: [2; 33],
    }
}

/// The request's event, as the merkle service hashes it.
fn said(id: u64) -> merkle_core::Leaf {
    merkle_core::Leaf {
        emitter: EMITTER,
        key: signing_core::request_key(id).to_vec(),
        value: record(id).packed(),
    }
}

/// Some other service's event.
fn other(n: u8) -> merkle_core::Leaf {
    merkle_core::Leaf {
        emitter: account!("tokens"),
        key: vec![n],
        value: vec![n; 40],
    }
}

/// What a chain is made from.
pub(crate) struct Plan {
    pub(crate) first: Vec<Who>,
    pub(crate) four: Vec<Who>,
    pub(crate) five: Vec<Who>,
    /// The code the third set's consensus names for `verify-k1`.
    pub(crate) five_code: u8,
    /// Added to every seed when signing: 0, the producers' own keys; any
    /// other number, keys that are not theirs.
    pub(crate) forged: u8,
    pub(crate) events: BTreeMap<u32, Vec<merkle_core::Leaf>>,
}

/// The chain of every test unless it says otherwise, with keys of one
/// kind.
pub(crate) fn plan(curve: Curve) -> Plan {
    let [prod, a, b, c, d, e] = [
        who("prod", curve, 1),
        who("a", curve, 2),
        who("b", curve, 3),
        who("c", curve, 4),
        who("d", curve, 5),
        who("e", curve, 6),
    ];
    Plan {
        first: vec![prod],
        four: vec![a, b, c, d],
        five: vec![a, b, c, e],
        five_code: 0x11,
        forged: 0,
        events: BTreeMap::from([
            (3, vec![said(1)]),
            (7, vec![other(1), said(2), other(2)]),
            (10, vec![said(3)]),
            (14, vec![other(3), other(4), said(4), other(5), other(6)]),
            (
                15,
                vec![
                    // A request's record with a byte after it, under its
                    // own key.
                    merkle_core::Leaf {
                        emitter: EMITTER,
                        key: signing_core::request_key(5).to_vec(),
                        value: [record(5).packed(), vec![0]].concat(),
                    },
                    // A request's record under its own key, said by
                    // another service.
                    merkle_core::Leaf {
                        emitter: account!("tokens"),
                        key: signing_core::request_key(6).to_vec(),
                        value: record(6).packed(),
                    },
                    // A request's record under another request's key.
                    merkle_core::Leaf {
                        emitter: EMITTER,
                        key: signing_core::request_key(9).to_vec(),
                        value: record(8).packed(),
                    },
                ],
            ),
        ]),
    }
}

pub(crate) struct Chain {
    /// The first producers, the four, and the four after the change.
    sets: [Consensus; 3],
    /// Every producer of the three sets, by the key it has there (one
    /// name may have another key in another set).
    people: Vec<(Claim, Who)>,
    forged: u8,
    headers: BTreeMap<u32, BlockHeader>,
    pub(crate) events: BTreeMap<u32, Vec<merkle_core::Leaf>>,
}

impl Plan {
    pub(crate) fn chain(self) -> Chain {
        let sets = [
            set(false, &self.first, 0x11),
            set(true, &self.four, 0x11),
            set(true, &self.five, self.five_code),
        ];
        let mut chain = Chain {
            sets,
            people: [&self.first[..], &self.four[..], &self.five[..]]
                .concat()
                .into_iter()
                .map(|who| (claim(who.curve, who.seed), who))
                .collect(),
            forged: self.forged,
            headers: Default::default(),
            events: self.events,
        };
        let mut previous = [0u8; 32];
        for number in 2..=17u32 {
            let (commit, new) = match number {
                2 => (2, Some(chain.sets[0].clone())),
                3 | 4 => (number, None),
                5 => (5, Some(chain.sets[1].clone())),
                9 => (7, Some(chain.sets[2].clone())),
                _ => (number - 2, None),
            };
            let hashes: Vec<Checksum256> = chain
                .events
                .get(&number)
                .map(|leaves| leaves.iter().map(merkle_core::leaf_hash).collect())
                .unwrap_or_default();
            let header = BlockHeader {
                previous,
                blockNum: number,
                time: Default::default(),
                producer: if number <= 5 {
                    self.first[0].name
                } else {
                    self.four[0].name
                },
                term: 1,
                commitNum: commit,
                consensusState: psibase::sha256(&psio::to_pssz(&chain.joint(number))),
                trxHash: [number as u8; 32],
                eventMerkleRoot: merkle_core::partition_root(
                    hashes.len() as u64,
                    merkle_core::root(&hashes),
                ),
                newConsensus: new,
                authCode: None,
                previousDelta: None,
                deltaSet: None,
            };
            previous = psibase::block_id(&header);
            chain.headers.insert(number, header);
        }
        chain
    }
}

impl Chain {
    /// The consensus block `number`'s header names.
    fn joint(&self, number: u32) -> JointConsensus {
        let [first, four, five] = &self.sets;
        let pending = |current: &Consensus, next: &Consensus, at: u32| JointConsensus {
            current: current.clone(),
            next: Some(PendingConsensus {
                consensus: next.clone(),
                blockNum: at,
            }),
        };
        let in_office = |current: &Consensus| JointConsensus {
            current: current.clone(),
            next: None,
        };
        match number {
            2 => pending(&Consensus::default(), first, 2),
            3 | 4 => in_office(first),
            5 => pending(first, four, 5),
            6..=8 => in_office(four),
            9..=11 => pending(four, five, 9),
            _ => in_office(five),
        }
    }

    fn bytes(&self, number: u32) -> Vec<u8> {
        psio::to_pssz(&self.headers[&number])
    }

    pub(crate) fn id(&self, number: u32) -> Checksum256 {
        psibase::block_id(&self.headers[&number])
    }

    /// The signature of the producer that has this key.
    fn signature(&self, key: &Claim, hash: &Checksum256) -> Vec<u8> {
        let (_, who) = self.people.iter().find(|(claim, _)| claim == key).unwrap();
        sign(who.curve, who.seed + self.forged, hash)
    }

    /// The commits of block `number` by these producers of a set.
    fn commits(
        &self,
        number: u32,
        set: &Consensus,
        signers: &[AccountNumber],
    ) -> Vec<ProducerConfirm> {
        set.data
            .producers()
            .iter()
            .filter(|producer| signers.contains(&producer.name))
            .map(|producer| ProducerConfirm {
                producer: producer.name,
                signature: self.signature(
                    &producer.auth,
                    &commit_signing_hash(&self.id(number), producer.name, &producer.auth),
                ),
            })
            .collect()
    }

    /// A deciding share of a set: the first of its producers, in order.
    fn deciding(set: &Consensus) -> Vec<AccountNumber> {
        let producers = set.data.producers();
        producers
            .iter()
            .take(bft_threshold(producers.len()))
            .map(|producer| producer.name)
            .collect()
    }

    /// Block `number` committed by a deciding share of the producers in
    /// office, and of the incoming ones during a change.
    fn confirm(&self, number: u32) -> BlockConfirm {
        let joint = self.joint(number);
        BlockConfirm {
            blockNum: number,
            commits: self.commits(number, &joint.current, &Self::deciding(&joint.current)),
            nextCommits: joint.next.map(|next| {
                self.commits(number, &next.consensus, &Self::deciding(&next.consensus))
            }),
            aggregate: None,
            nextAggregate: None,
        }
    }

    /// The two changes of producers: out of the first set, proven by the
    /// signature of block 5; and of one of the four, proven by both sets'
    /// commits of block 9.
    fn changes(&self) -> Vec<ProducerChange> {
        let signer = self.sets[0]
            .data
            .producers()
            .iter()
            .find(|producer| producer.name == self.headers[&5].producer)
            .unwrap();
        vec![
            ProducerChange {
                started: self.bytes(5),
                committed: Vec::new(),
                ended: self.bytes(5),
                confirm: None,
                signature: Some(self.signature(&signer.auth, &block_signing_hash(&self.id(5)))),
                finality: None,
            },
            ProducerChange {
                started: self.bytes(9),
                committed: self.bytes(9),
                ended: self.bytes(11),
                confirm: Some(self.confirm(9)),
                signature: None,
                finality: None,
            },
        ]
    }

    /// What `merkle+1`'s `descent` answers.
    pub(crate) fn descent(&self) -> DescentProof {
        DescentProof {
            first: self.bytes(2),
            changes: self.changes(),
        }
    }

    /// What `merkle+1` answers for block `event`, whose finality it shows
    /// by the commits of block `confirmed`, to a daemon that has followed
    /// `known` changes.
    pub(crate) fn block(&self, event: u32, confirmed: u32, known: usize) -> BlockProof {
        let ended = (confirmed > 5) as usize + (confirmed > 11) as usize;
        let changes = self.changes()[known..ended].to_vec();
        BlockProof {
            from: (!changes.is_empty()).then(|| {
                psio::to_pssz(&JointConsensus {
                    current: self.sets[known].clone(),
                    next: None,
                })
            }),
            changes,
            consensus: psio::to_pssz(&self.joint(confirmed)),
            headers: (event..=confirmed)
                .map(|number| self.bytes(number))
                .collect(),
            confirm: self.confirm(confirmed),
        }
    }

    /// The place of leaf `index` of block `number`, and the hashes beside
    /// it.
    pub(crate) fn path(&self, number: u32, index: usize) -> EventPath {
        let hashes: Vec<Checksum256> = self.events[&number]
            .iter()
            .map(merkle_core::leaf_hash)
            .collect();
        EventPath {
            event: index as u16,
            partition: 0,
            count: hashes.len() as u32,
            siblings: merkle_core::path(&hashes, index).unwrap(),
        }
    }

    /// A daemon that has followed `changes` changes of this chain.
    pub(crate) fn stands(&self, changes: usize) -> Followed {
        Followed {
            chain: self.id(2),
            consensus: settled(&self.sets[changes]),
            changes: changes as u32,
        }
    }
}

fn wrong(text: &str) -> Result<Shown, No> {
    Err(No::Wrong(text.into()))
}

const NOT_UNDER: &str = "a leaf claimed is not under its partition's root by its path";
const NOT_SIGNED: &str = "a producer's signature in the proof is not that producer's";
const NOT_LED_TO: &str = "the producer changes do not lead to the consensus the claim names";

/// A REQUEST IN A FINAL BLOCK IS SHOWN, wherever the daemon stands: with
/// the producers of today, or one or two changes of producers back, which
/// the proof then follows. With keys of either kind a daemon verifies.
#[test]
fn a_request_in_a_final_block_is_shown_from_where_the_daemon_stands() {
    for curve in [Curve::K1, Curve::R1] {
        let chain = plan(curve).chain();
        let value = record(4).packed();
        let path = chain.path(14, 2);
        // Block 14, final by the commits of block 15.
        for known in 0..=2 {
            let shown = request(
                &chain.stands(known),
                &Handed {
                    value: &value,
                    path: &path,
                    block: &chain.block(14, 15, known),
                },
            );
            assert_eq!(
                shown,
                Ok(Shown {
                    request: record(4),
                    block: chain.id(14),
                    followed: chain.stands(2),
                }),
                "{curve:?}, from {known} changes"
            );
        }
        // By the commits of block 14 itself.
        assert!(request(
            &chain.stands(2),
            &Handed {
                value: &value,
                path: &path,
                block: &chain.block(14, 14, 2),
            },
        )
        .is_ok());

        // Block 7, while the four were in office: a daemon that stands
        // with them stays there, and one that stands with the first
        // producers is taken to them.
        for known in 0..=1 {
            let shown = request(
                &chain.stands(known),
                &Handed {
                    value: &record(2).packed(),
                    path: &chain.path(7, 1),
                    block: &chain.block(7, 8, known),
                },
            )
            .unwrap();
            assert_eq!(
                (shown.request, shown.block, shown.followed),
                (record(2), chain.id(7), chain.stands(1))
            );
        }

        // Block 10, during the change. By its own commits, of both sets:
        // the daemon stays with the four, who are still in office. By the
        // commits of block 12, after the change: it is taken to the new
        // four.
        for (confirmed, after) in [(10, 1), (12, 2)] {
            let shown = request(
                &chain.stands(1),
                &Handed {
                    value: &record(3).packed(),
                    path: &chain.path(10, 0),
                    block: &chain.block(10, confirmed, 1),
                },
            )
            .unwrap();
            assert_eq!(
                (shown.request, shown.block, shown.followed),
                (record(3), chain.id(10), chain.stands(after))
            );
        }
    }
}

/// WHAT IS NOT A PROOF IS WRONG, each for its own reason. Every case
/// starts from the proof that the test above accepts.
#[test]
fn what_is_not_a_proof_of_the_request_is_wrong() {
    let chain = plan(Curve::K1).chain();
    let held = chain.stands(2);
    let value = record(4).packed();
    let path = chain.path(14, 2);
    let block = chain.block(14, 15, 2);
    let with = |value: &[u8], path: &EventPath, block: &BlockProof| {
        request(&held, &Handed { value, path, block })
    };
    assert!(with(&value, &path, &block).is_ok());

    // THE VALUE. Another digest; another request's record.
    let mut other_digest = record(4);
    other_digest.digest[0] ^= 1;
    assert_eq!(
        with(&other_digest.packed(), &path, &block),
        wrong(NOT_UNDER)
    );
    assert_eq!(with(&record(7).packed(), &path, &block), wrong(NOT_UNDER));

    // THE PATH. Another hash beside it, another place, a partition the
    // block has not. (Not the number of leaves: a header's root does not
    // commit to it today, `merkle_core::partition_root`, and a path that
    // fits two numbers shows the same leaf under the same root.)
    let mut changed = path.clone();
    changed.siblings[0][0] ^= 1;
    assert_eq!(with(&value, &changed, &block), wrong(NOT_UNDER));
    let mut changed = path.clone();
    changed.event = 3;
    assert_eq!(with(&value, &changed, &block), wrong(NOT_UNDER));
    let mut changed = path.clone();
    changed.partition = 1;
    assert_eq!(
        with(&value, &changed, &block),
        wrong("a path names a partition the block has not")
    );

    // THE BLOCK. The path is of block 14: no other block's header holds
    // the leaf.
    assert_eq!(
        with(&value, &path, &chain.block(13, 15, 2)),
        wrong(NOT_UNDER)
    );

    // LEAVES THAT ARE IN A FINAL BLOCK AND ARE NOT A REQUEST (block 15,
    // final by block 16). A record with a byte after it; a record said by
    // another service; a record under another request's key.
    let block_15 = chain.block(15, 16, 2);
    assert_eq!(
        with(&chain.events[&15][0].value, &chain.path(15, 0), &block_15),
        wrong("the event's value is not exactly a request's record")
    );
    assert_eq!(
        with(&record(6).packed(), &chain.path(15, 1), &block_15),
        wrong(NOT_UNDER)
    );
    assert_eq!(
        with(&record(8).packed(), &chain.path(15, 2), &block_15),
        wrong(NOT_UNDER)
    );

    // THE HEADERS. None; one that is not a header; the confirm's block
    // left out; a block skipped.
    let mut changed = block.clone();
    changed.headers.clear();
    assert_eq!(
        with(&value, &path, &changed),
        wrong("the proof's first header is not a block header")
    );
    let mut changed = block.clone();
    changed.headers[0].pop();
    assert_eq!(
        with(&value, &path, &changed),
        wrong("the proof's first header is not a block header")
    );
    let mut changed = block.clone();
    changed.headers.pop();
    assert_eq!(
        with(&value, &path, &changed),
        wrong("the confirm is for another block than the last header")
    );
    let mut changed = chain.block(14, 16, 2);
    changed.headers.remove(1);
    assert_eq!(
        with(&value, &path, &changed),
        wrong("the proof's headers are not a chain: one does not name the one before")
    );

    // THE COMMITS. One signature changed; one commit short of a deciding
    // share; the commits of another block; a signature by another key.
    let mut changed = block.clone();
    changed.confirm.commits[1].signature[40] ^= 1;
    assert_eq!(with(&value, &path, &changed), wrong(NOT_SIGNED));
    let mut changed = block.clone();
    changed.confirm.commits.pop();
    assert_eq!(
        with(&value, &path, &changed),
        wrong("the confirm has not the commits of a deciding share of the producers")
    );
    let mut changed = block.clone();
    changed.confirm.commits = chain.confirm(16).commits;
    assert_eq!(with(&value, &path, &changed), wrong(NOT_SIGNED));
    let mut changed = block.clone();
    let commit = &mut changed.confirm.commits[0];
    commit.signature = sign(
        Curve::K1,
        99,
        &commit_signing_hash(
            &chain.id(15),
            commit.producer,
            &chain.sets[2].data.producers()[0].auth,
        ),
    );
    assert_eq!(with(&value, &path, &changed), wrong(NOT_SIGNED));

    // WHERE THE DAEMON STANDS. A proof by the producers of today is no
    // proof to a daemon that stands elsewhere, and a proof that starts
    // from other producers than the daemon's is none.
    assert_eq!(
        request(
            &chain.stands(1),
            &Handed {
                value: &value,
                path: &path,
                block: &block
            }
        ),
        wrong(NOT_LED_TO)
    );
    assert_eq!(
        request(
            &Followed {
                consensus: [9; 32],
                ..chain.stands(0)
            },
            &Handed {
                value: &value,
                path: &path,
                block: &chain.block(14, 15, 0)
            }
        ),
        wrong("the consensus the proof starts from is not the one the claim names")
    );
}

/// THE NODE THIS IS ALL FOR: one that invents a request. It can make a
/// block that holds it, and headers and commits around the block. It does
/// not have the producers' keys.
#[test]
fn a_node_that_invents_a_request_gets_nothing() {
    let chain = plan(Curve::K1).chain();
    let invented = said(77);
    let value = record(77).packed();
    let with_it = |mut plan: Plan| {
        plan.events.insert(14, vec![other(3), invented.clone()]);
        plan.chain()
    };

    // The chain's own producers by name and by key, in a block of the
    // node's making: the commits are signed with keys that are not theirs.
    let mut forged = plan(Curve::K1);
    forged.forged = 100;
    let forged = with_it(forged);
    assert_eq!(forged.stands(2), chain.stands(2));
    assert_eq!(
        request(
            &chain.stands(2),
            &Handed {
                value: &value,
                path: &forged.path(14, 1),
                block: &forged.block(14, 15, 2),
            },
        ),
        wrong(NOT_SIGNED)
    );
    // The same, as a change of producers the daemon has not followed yet:
    // the change is signed with keys that are not the old producers'.
    assert_eq!(
        request(
            &chain.stands(1),
            &Handed {
                value: &value,
                path: &forged.path(14, 1),
                block: &forged.block(14, 15, 1),
            },
        ),
        wrong(NOT_SIGNED)
    );

    // Producers of the node's own, with their own keys: every signature
    // verifies, and they are not the producers the daemon follows.
    let mut own = plan(Curve::K1);
    for who in own.five.iter_mut() {
        who.seed += 50;
    }
    let own = with_it(own);
    let handed = own.block(14, 15, 2);
    assert_eq!(
        request(
            &chain.stands(2),
            &Handed {
                value: &value,
                path: &own.path(14, 1),
                block: &handed,
            },
        ),
        wrong(NOT_LED_TO)
    );
    // And with the true producers named beside its own headers.
    let mut named = handed.clone();
    named.consensus = chain.block(14, 15, 2).consensus;
    assert_eq!(
        request(
            &chain.stands(2),
            &Handed {
                value: &value,
                path: &own.path(14, 1),
                block: &named,
            },
        ),
        wrong("the last header names another consensus than the one given")
    );
    // (To the node's own producers' daemon, the node's proof is one.)
    assert!(request(
        &own.stands(2),
        &Handed {
            value: &value,
            path: &own.path(14, 1),
            block: &handed,
        },
    )
    .is_ok());
}

/// WHAT IS NOT A FAULT OF THE PROOF, and can never show this daemon the
/// request.
#[test]
fn a_proof_this_daemon_cannot_read_is_never_and_is_not_called_wrong() {
    // A crash-tolerant chain: block 3, while the first producers are in
    // office.
    let chain = plan(Curve::K1).chain();
    assert_eq!(
        request(
            &chain.stands(0),
            &Handed {
                value: &record(1).packed(),
                path: &chain.path(3, 0),
                block: &chain.block(3, 4, 0),
            },
        ),
        Err(No::Never(
            "the chain is crash-tolerant: it gives no proof that a block is irreversible".into()
        ))
    );

    // Finality by one aggregated signature.
    let value = record(4).packed();
    let path = chain.path(14, 2);
    let mut aggregated = chain.block(14, 15, 2);
    aggregated.confirm.aggregate = Some(AggregateConfirm {
        signers: vec![7],
        signature: vec![1; 96],
    });
    assert_eq!(
        request(
            &chain.stands(2),
            &Handed {
                value: &value,
                path: &path,
                block: &aggregated,
            },
        ),
        Err(No::Never(
            "a chain that proves finality with one aggregated signature is not accepted yet".into()
        ))
    );

    // Producers who changed to another version of their verify service:
    // the daemon that stands before the change follows them no further.
    let mut upgraded = plan(Curve::K1);
    upgraded.five_code = 0x12;
    let upgraded = upgraded.chain();
    let refused = request(
        &upgraded.stands(1),
        &Handed {
            value: &value,
            path: &upgraded.path(14, 2),
            block: &upgraded.block(14, 15, 1),
        },
    );
    assert!(
        matches!(&refused, Err(No::Never(why)) if why.contains("names a later point to start from")),
        "{refused:?}"
    );
    // (A daemon told to start after the change reads the same block.)
    assert!(request(
        &upgraded.stands(2),
        &Handed {
            value: &value,
            path: &upgraded.path(14, 2),
            block: &upgraded.block(14, 15, 2),
        },
    )
    .is_ok());

    // Producers with no key sign nothing. A chain started with no block
    // key has such a first producer: its line cannot be followed from its
    // first block, and the node that shows the line has not lied.
    let no_key = |refused: Result<Followed, No>| {
        matches!(&refused, Err(No::Never(why)) if why.starts_with("the chain has producers with no key")
            && why.ends_with("names a later point to start from"))
    };
    let mut unsigned = plan(Curve::K1);
    unsigned.first = vec![who("prod", Curve::NoKey, 1)];
    let unsigned = unsigned.chain();
    assert!(no_key(first(&unsigned.id(2), &unsigned.descent())));
    // (A daemon told to start after them reads a request the four with
    // keys made final.)
    assert!(request(
        &unsigned.stands(1),
        &Handed {
            value: &record(2).packed(),
            path: &unsigned.path(7, 1),
            block: &unsigned.block(7, 8, 1),
        },
    )
    .is_ok());
    // And one of the producers in office with no key: its commit is one
    // of those handed for the block.
    let mut unsigned = plan(Curve::K1);
    unsigned.four[3] = who("d", Curve::NoKey, 5);
    let unsigned = unsigned.chain();
    let mut block = unsigned.block(7, 8, 1);
    block.confirm.commits = unsigned.commits(
        8,
        &unsigned.sets[1],
        &[account!("a"), account!("b"), account!("d")],
    );
    assert!(no_key(
        request(
            &unsigned.stands(1),
            &Handed {
                value: &record(2).packed(),
                path: &unsigned.path(7, 1),
                block: &block,
            },
        )
        .map(|shown| shown.followed)
    ));
}

/// A PRODUCER'S KEY OF A KIND THE DAEMON DOES NOT VERIFY is said, with
/// its verify service, and is never counted as a signature. But a proof
/// with a signature that is wrong is wrong, whatever else is in it.
#[test]
fn a_key_of_a_kind_not_verified_here_is_said_and_never_counted() {
    // Commits are given in the order of the producers' accounts. The one
    // whose key is not verified is named so that it stands between two
    // that are: a wrong signature is then met before it and after it.
    let number = |name: &str| AccountNumber::from_exact(name).unwrap().value;
    let name = ["x", "m", "ab", "bb", "b2", "c1"]
        .into_iter()
        .find(|name| {
            let before = ["a", "b", "c"]
                .iter()
                .filter(|other| number(other) < number(name))
                .count();
            before == 1 || before == 2
        })
        .unwrap();
    let before = ["a", "b", "c"]
        .into_iter()
        .find(|other| number(other) < number(name))
        .unwrap();
    let after = ["a", "b", "c"]
        .into_iter()
        .find(|other| number(other) > number(name))
        .unwrap();
    let x = who(name, Curve::Unread, 9);
    let mut plan = plan(Curve::K1);
    plan.first.push(x);
    plan.four[3] = x;
    plan.five[2] = x;
    let chain = plan.chain();
    let value = record(2).packed();
    let path = chain.path(7, 1);
    let names = |names: &[&str]| -> Vec<AccountNumber> {
        names
            .iter()
            .map(|name| AccountNumber::from_exact(name).unwrap())
            .collect()
    };
    let by = |signers: &[&str]| {
        let mut block = chain.block(7, 8, 1);
        block.confirm.commits = chain.commits(8, &chain.sets[1], &names(signers));
        block
    };
    let with = |block: &BlockProof| {
        request(
            &chain.stands(1),
            &Handed {
                value: &value,
                path: &path,
                block,
            },
        )
    };
    // Three of the four whose keys the daemon verifies: shown.
    assert!(with(&by(&["a", "b", "c"])).is_ok());
    // Two of them and the one it cannot verify: not three.
    let block = by(&[before, name, after]);
    assert_eq!(
        block
            .confirm
            .commits
            .iter()
            .map(|commit| commit.producer == x.name)
            .collect::<Vec<_>>(),
        [false, true, false]
    );
    // It is said by its producer's name and its key's kind.
    let unread = |who: &str| {
        No::Never(format!(
            "the producer {who} has a key of a kind this daemon does not verify (its verify \
             service is verify-384): the daemon verifies verify-k1 and verify-r1 keys"
        ))
    };
    assert_eq!(with(&block), Err(unread(name)));
    // The same with one of the two changed, the one before the unread
    // key or the one after it: wrong, not unread.
    for index in [0, 2] {
        let mut block = block.clone();
        block.confirm.commits[index].signature[3] ^= 1;
        assert_eq!(with(&block), wrong(NOT_SIGNED), "commit {index}");
    }
    // The same key met in a change of producers the proof follows (its
    // commit of block 9, as one of the four): named there too.
    assert_eq!(
        request(
            &chain.stands(1),
            &Handed {
                value: &record(4).packed(),
                path: &chain.path(14, 2),
                block: &chain.block(14, 16, 1),
            },
        ),
        Err(unread(name))
    );
    // And as the first producer's: the block signature that proves the
    // change out of the first set is its.
    let mut plan = self::plan(Curve::K1);
    plan.first = vec![who("prod", Curve::Unread, 1), who("z", Curve::K1, 7)];
    let chain = plan.chain();
    assert_eq!(first(&chain.id(2), &chain.descent()), Err(unread("prod")));
}

/// A PROOF THAT FOLLOWS MORE CHANGES THAN ONE PROOF MAY ASK SIGNATURES
/// FOR (the relay's limit is 256) is not wrong: the daemon is behind. It
/// follows the producers from the chain's first block, which has no such
/// limit, and is then shown the request.
#[test]
fn a_daemon_too_far_behind_for_one_proof_follows_the_producers_first() {
    let mut plan = plan(Curve::K1);
    let many: Vec<Who> = (0..131u8)
        .map(|n| who(&format!("p{n}"), Curve::K1, n + 2))
        .collect();
    plan.four = many[..130].to_vec();
    plan.five = many[1..].to_vec();
    let chain = plan.chain();
    let value = record(4).packed();
    let path = chain.path(14, 2);
    // One block signature, 87 commits of each set for the change, 87 for
    // the block: 262.
    assert_eq!(
        request(
            &chain.stands(0),
            &Handed {
                value: &value,
                path: &path,
                block: &chain.block(14, 15, 0),
            },
        ),
        Err(No::Behind(
            "the proof asks for more signatures to be checked than one proof may".into()
        ))
    );
    let caught_up = follow(&chain.stands(0), &chain.descent());
    assert_eq!(caught_up, Ok(chain.stands(2)));
    assert!(request(
        &caught_up.unwrap(),
        &Handed {
            value: &value,
            path: &path,
            block: &chain.block(14, 15, 2),
        },
    )
    .is_ok());
}

/// THE PRODUCERS ARE FOLLOWED FROM THE CHAIN'S FIRST BLOCK, whose id is
/// the chain id the provider named; and a daemon that already stands
/// somewhere is taken forward along that line, and never back or aside.
#[test]
fn the_producers_are_followed_from_the_chains_first_block() {
    let chain = plan(Curve::K1).chain();
    let descent = chain.descent();
    assert_eq!(first(&chain.id(2), &descent), Ok(chain.stands(2)));
    let mut shorter = descent.clone();
    shorter.changes.pop();
    assert_eq!(first(&chain.id(2), &shorter), Ok(chain.stands(1)));

    // Another chain than the one named.
    assert_eq!(
        first(&[7; 32], &descent),
        Err(No::Wrong(
            "the header given is not the chain's first block: its id is not the chain id".into()
        ))
    );
    // A change nobody signed: the block signature out of the first
    // producers, a commit out of the four.
    let mut changed = descent.clone();
    changed.changes[0].signature.as_mut().unwrap()[5] ^= 1;
    assert_eq!(
        first(&chain.id(2), &changed),
        Err(No::Wrong(NOT_SIGNED.into()))
    );
    let mut changed = descent.clone();
    changed.changes[1].confirm.as_mut().unwrap().commits[2].signature[5] ^= 1;
    assert_eq!(
        first(&chain.id(2), &changed),
        Err(No::Wrong(NOT_SIGNED.into()))
    );

    // From where a daemon stands: forward to the line's end.
    for stands in 0..=2 {
        assert_eq!(follow(&chain.stands(stands), &descent), Ok(chain.stands(2)));
    }
    // Its chain is the one it stands on, not one the node names.
    assert_eq!(
        follow(
            &Followed {
                chain: [7; 32],
                ..chain.stands(1)
            },
            &descent
        ),
        Err(No::Wrong(
            "the header given is not the chain's first block: its id is not the chain id".into()
        ))
    );
    // A node that is behind the daemon: not yet.
    assert_eq!(
        follow(&chain.stands(2), &shorter),
        Err(No::NotYet(
            "the node shows fewer changes of producers than this daemon has followed".into()
        ))
    );
    // A line that does not hold the producers the daemon stands with, at
    // the start, in the middle or at the end: another line.
    for stands in 0..=2 {
        assert_eq!(
            follow(
                &Followed {
                    consensus: [9; 32],
                    ..chain.stands(stands)
                },
                &descent
            ),
            Err(No::Wrong(
                "the line of producers shown does not pass through the producers this daemon \
                 has followed to"
                    .into()
            )),
            "standing at {stands}"
        );
    }
}

/// n - s, both big-endian: the other s that verifies with the same r.
fn other_s(order: &str, s: &[u8]) -> Vec<u8> {
    let order = relay_core::unhex32(order).unwrap();
    let mut out = vec![0u8; 32];
    let mut borrow = 0i16;
    for index in (0..32).rev() {
        let digit = order[index] as i16 - s[index] as i16 - borrow;
        borrow = (digit < 0) as i16;
        out[index] = (digit + 256 * borrow) as u8;
    }
    out
}

/// EACH KIND OF KEY IS VERIFIED AS ITS VERIFY SERVICE VERIFIES IT
/// (`packages/system/VerifyK1`, `VerifyR1`): what the chain's own nodes
/// would refuse of a producer, a daemon refuses.
#[test]
fn each_kind_of_key_is_verified_as_its_verify_service_does() {
    let hash: Checksum256 = [0x5a; 32];
    for (curve, service, algorithm, order) in [
        (
            Curve::K1,
            psibase::VERIFY_K1,
            &K1_ALGORITHM[..],
            "fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141",
        ),
        (
            Curve::R1,
            psibase::VERIFY_R1,
            &R1_ALGORITHM[..],
            "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551",
        ),
    ] {
        let good = SignatureCheck {
            hash,
            claim: claim(curve, 7),
            signature: sign(curve, 7, &hash),
        };
        assert_eq!(good.claim.service, service);
        assert_eq!(verifies(&good), Some(true), "{curve:?}");
        let check = |change: &dyn Fn(&mut SignatureCheck)| {
            let mut changed = good.clone();
            change(&mut changed);
            verifies(&changed)
        };
        // The same key written as an uncompressed point.
        let uncompressed = match curve {
            Curve::K1 => k1(7)
                .verifying_key()
                .to_encoded_point(false)
                .as_bytes()
                .to_vec(),
            _ => r1(7)
                .verifying_key()
                .to_encoded_point(false)
                .as_bytes()
                .to_vec(),
        };
        assert_eq!(uncompressed.len(), 65);
        assert_eq!(
            check(&|c| c.claim.rawData = spki(algorithm, &uncompressed).into()),
            Some(true)
        );

        // Another hash, another key, a signature by another key.
        assert_eq!(check(&|c| c.hash[0] ^= 1), Some(false));
        assert_eq!(check(&|c| c.claim = claim(curve, 8)), Some(false));
        assert_eq!(check(&|c| c.signature = sign(curve, 8, &hash)), Some(false));
        // s in the high half: the other signature of the same hash that
        // the arithmetic takes, and the verify service does not.
        assert_eq!(
            check(&|c| {
                let s = other_s(order, &c.signature[32..]);
                c.signature[32..].copy_from_slice(&s)
            }),
            Some(false),
            "{curve:?}: s in the high half"
        );
        // Not 64 bytes; r or s that is no number of the curve.
        assert_eq!(check(&|c| c.signature.push(0)), Some(false));
        assert_eq!(check(&|c| c.signature.truncate(63)), Some(false));
        assert_eq!(check(&|c| c.signature[..32].fill(0)), Some(false));
        assert_eq!(check(&|c| c.signature[32..].fill(0)), Some(false));
        assert_eq!(check(&|c| c.signature[..32].fill(0xff)), Some(false));
        // A key that is not exactly the curve's SubjectPublicKeyInfo: a
        // byte after it; the hybrid form of the point; a point that is
        // not on the curve.
        assert_eq!(
            check(&|c| {
                let mut longer = c.claim.rawData.to_vec();
                longer.push(0);
                c.claim.rawData = longer.into()
            }),
            Some(false)
        );
        let mut hybrid = uncompressed.clone();
        hybrid[0] = 0x06 | (uncompressed[64] & 1);
        assert_eq!(
            check(&|c| c.claim.rawData = spki(algorithm, &hybrid).into()),
            Some(false)
        );
        let mut off = uncompressed.clone();
        off[64] ^= 1;
        assert_eq!(
            check(&|c| c.claim.rawData = spki(algorithm, &off).into()),
            Some(false)
        );
        // The key under the other curve's service.
        let other = if service == psibase::VERIFY_K1 {
            psibase::VERIFY_R1
        } else {
            psibase::VERIFY_K1
        };
        assert_eq!(check(&|c| c.claim.service = other), Some(false));

        // Any other verify service: not verified, and not guessed at.
        for service in [
            psibase::VERIFY_BR1,
            psibase::VERIFY_384,
            psibase::VERIFY_BLS,
            account!("verify-rly"),
        ] {
            assert_eq!(check(&|c| c.claim.service = service), None, "{service}");
        }
    }
}

/// A THIRD WAY OF WRITING A POINT, which the P-256 library reads as the
/// key and the verify service does not take: 05, then x alone.
#[test]
fn a_point_written_another_way_than_the_verify_service_takes_is_no_key() {
    let hash: Checksum256 = [0x5a; 32];
    // A key whose point the library reads back from this form.
    let (seed, compact) = (1..=255u8)
        .find_map(|seed| {
            let mut compact = vec![5u8];
            compact.extend_from_slice(
                &r1(seed).verifying_key().to_encoded_point(true).as_bytes()[1..],
            );
            let read = p256::ecdsa::VerifyingKey::from_sec1_bytes(&compact).ok()?;
            (read == *r1(seed).verifying_key()).then_some((seed, compact))
        })
        .unwrap();
    let good = SignatureCheck {
        hash,
        claim: claim(Curve::R1, seed),
        signature: sign(Curve::R1, seed, &hash),
    };
    assert_eq!(verifies(&good), Some(true));
    let mut written = good.clone();
    written.claim.rawData = spki(&R1_ALGORITHM, &compact).into();
    assert_eq!(verifies(&written), Some(false));
}
