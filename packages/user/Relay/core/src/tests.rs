//! Pins the bytes this crate reads and writes, and what its checks refuse.

use super::*;
use merkle_core::range::{range_path, range_root};
use psibase::{account, BlockHeader};

fn hash(n: u32) -> Checksum256 {
    psibase::sha256(&n.to_le_bytes())
}

/// A HEADER IS READ WHERE THE NODE PUTS IT: the members read from the
/// bytes are those of the node's own type, for a header with and without
/// its optional members, and the id is the node's.
#[test]
fn the_header_is_read_where_the_node_puts_it() {
    let plain = BlockHeader {
        previous: hash(1),
        blockNum: 0x01020304,
        time: Default::default(),
        producer: account!("prod"),
        term: 0x0a0b0c0d,
        commitNum: 0x05060708,
        consensusState: hash(2),
        trxHash: hash(3),
        eventMerkleRoot: hash(4),
        newConsensus: None,
        authCode: None,
        previousDelta: None,
        deltaSet: None,
        deploymentRoot: None,
    };
    let with_consensus = BlockHeader {
        newConsensus: Some(Default::default()),
        ..plain.clone()
    };
    for header in [plain, with_consensus] {
        let bytes = psio::to_pssz(&header);
        let read = read_header(&bytes).unwrap();
        assert_eq!(read.previous, header.previous);
        assert_eq!(read.blockNum, header.blockNum);
        assert_eq!(read.commitNum, header.commitNum);
        assert_eq!(read.consensusState, header.consensusState);
        assert_eq!(read.eventMerkleRoot, header.eventMerkleRoot);
        assert_eq!(read.id, psibase::block_id(&header));
        // Bytes that are not a header.
        assert_eq!(read_header(&bytes[..100]), None);
    }
}

/// THE KEY AND THE LEAF OF A MESSAGE: the key is the pssz bytes of
/// (toChain, seq), 41 bytes; the leaf is (relay, key, the message's bytes).
#[test]
fn the_key_and_leaf_of_a_message() {
    let to = hash(9);
    let key = message_key(&to, 0x0102030405060708);
    let mut expected = vec![40u8];
    expected.extend_from_slice(&to[..]);
    expected.extend_from_slice(&0x0102030405060708u64.to_le_bytes());
    assert_eq!(key, expected);
    let record = Record {
        fromChain: hash(8),
        toChain: to,
        seq: 0x0102030405060708,
        fromService: account!("alice"),
        toService: account!("bob"),
        expires: 0x1112131415161718,
        bodyHash: hash(9),
    };
    let bytes = psio::to_pssz(&record);
    assert_eq!(psio::from_pssz::<Record>(&bytes).unwrap(), record);
    assert_eq!(
        message_leaf(&to, record.seq, &bytes),
        leaf_hash(&Leaf {
            emitter: RELAY,
            key,
            value: bytes.clone()
        })
    );

    // THE RECORD'S BYTES, AS THEY ARE NOW (the type is not settled: a
    // record may come to name its channels): its members in order, the
    // numbers least significant byte first, the accounts as their
    // numbers: 128 bytes, after one byte that says so (the size of the
    // members there are, which a type that can still grow begins with).
    // 129 bytes, and no body.
    let mut current = vec![128u8];
    current.extend_from_slice(&hash(8)[..]);
    current.extend_from_slice(&to[..]);
    current.extend_from_slice(&0x0102030405060708u64.to_le_bytes());
    current.extend_from_slice(&account!("alice").value.to_le_bytes());
    current.extend_from_slice(&account!("bob").value.to_le_bytes());
    current.extend_from_slice(&0x1112131415161718i64.to_le_bytes());
    current.extend_from_slice(&hash(9)[..]);
    assert_eq!((bytes.len(), bytes), (129, current));

    // A NOTICE'S BODY is rebuilt by anyone from the voided message's
    // number and body hash: 40 bytes, with no size before them (the type
    // is closed).
    let told = Voided {
        seq: 7,
        bodyHash: hash(9),
    };
    let mut body = 7u64.to_le_bytes().to_vec();
    body.extend_from_slice(&hash(9)[..]);
    assert_eq!(told.body(), body);
}

/// A wire form with a header in it as bytes is the wire form with the
/// node's type in that place: relay.md declares `vector<BlockHeader>` and
/// `JointConsensus`; this crate reads the same bytes as carried.
#[test]
fn bytes_in_place_of_a_record_are_the_same_wire_form() {
    #[derive(psio::PsszPack, psio::PsszUnpack)]
    struct Typed {
        consensus: psibase::JointConsensus,
        headers: Vec<BlockHeader>,
    }
    #[derive(psio::PsszPack, psio::PsszUnpack)]
    struct Carried {
        consensus: Vec<u8>,
        headers: Vec<Vec<u8>>,
    }
    let header = BlockHeader {
        blockNum: 7,
        previous: hash(1),
        ..Default::default()
    };
    let typed = Typed {
        consensus: Default::default(),
        headers: vec![header.clone(), header.clone()],
    };
    let carried = Carried {
        consensus: psio::to_pssz(&typed.consensus),
        headers: vec![psio::to_pssz(&header), psio::to_pssz(&header)],
    };
    assert_eq!(psio::to_pssz(&typed), psio::to_pssz(&carried));
}

/// One block with `count` events in a range of `length` blocks, and the
/// claim and proof for the events at `places`.
fn events_case(
    length: u32,
    checkpoint: u32,
    block: u32,
    count: u32,
    places: &[u32],
) -> (EventsClaim, EventsProof) {
    let leaves: Vec<Checksum256> = (0..count)
        .map(|n| {
            leaf_hash(&Leaf {
                emitter: RELAY,
                key: vec![n as u8],
                value: vec![],
            })
        })
        .collect();
    let block_root = merkle_core::root(&leaves);
    let mut range: Vec<Checksum256> = vec![[0u8; 32].into(); length as usize];
    let place = (block - (checkpoint - length)) as usize;
    range[place] = block_root;
    range[0] = if place == 0 { block_root } else { hash(77) };
    let claim = EventsClaim {
        chain: hash(1),
        checkpoint,
        rangeRoot: range_root(&range),
        leaves: places.iter().map(|p| leaves[*p as usize]).collect(),
    };
    let proof = EventsProof {
        block,
        siblings: range_path(&range, place).unwrap(),
        partitionRoots: vec![block_root],
        paths: places
            .iter()
            .map(|p| EventPath {
                event: *p as u16,
                partition: 0,
                count,
                siblings: merkle_core::path(&leaves, *p as usize).unwrap(),
            })
            .collect(),
    };
    (claim, proof)
}

/// AN EVENTS PROOF: accepted as built; refused for every alteration.
#[test]
fn an_events_proof_is_checked_against_its_claim() {
    for (length, checkpoint, block, count, places) in [
        (4u32, 8u32, 5u32, 1u32, vec![0u32]),
        (128, 256, 255, 5, vec![0, 4, 2]),
        (128, 128, 2, 3, vec![1]),
        (2, 6, 4, 9, vec![8]),
    ] {
        let (claim, proof) = events_case(length, checkpoint, block, count, &places);
        assert_eq!(check_events(&claim, &proof), Ok(()));
        let refused = |change: &dyn Fn(&mut EventsClaim, &mut EventsProof)| {
            let (mut c, mut p) = (claim.clone(), proof.clone());
            change(&mut c, &mut p);
            check_events(&c, &p).is_err()
        };
        assert!(refused(&|c, _| c.leaves[0] = hash(5)), "another leaf");
        assert!(refused(&|c, _| c.rangeRoot = hash(5)), "another range root");
        assert!(
            refused(&|c, _| c.checkpoint += length),
            "another checkpoint"
        );
        assert!(
            refused(&|c, _| c.checkpoint += 1),
            "a checkpoint that is not one"
        );
        assert!(refused(&|c, _| c.leaves.clear()), "no leaf");
        assert!(
            refused(&|c, _| c.leaves.push(hash(5))),
            "a leaf without a path"
        );
        assert!(refused(&|_, p| p.block ^= 1), "another block of the range");
        assert!(
            refused(&|_, p| p.block = checkpoint),
            "a block past the range"
        );
        assert!(
            refused(&|_, p| p.siblings[0] = hash(5)),
            "an altered range path"
        );
        assert!(
            refused(&|_, p| {
                p.siblings.pop();
            }),
            "a shorter range path"
        );
        assert!(
            refused(&|_, p| p.siblings.push(hash(5))),
            "a longer range path"
        );
        assert!(
            refused(&|_, p| p.partitionRoots[0] = hash(5)),
            "another partition root"
        );
        assert!(
            refused(&|_, p| p.partitionRoots.push(hash(5))),
            "a second partition"
        );
        assert!(
            refused(&|_, p| p.paths[0].partition = 1),
            "another partition"
        );
        assert!(
            refused(&|_, p| p.paths[0].count += 1 + count),
            "another count"
        );
        assert!(
            refused(&|_, p| p.paths[0].siblings.push(hash(5))),
            "a longer path"
        );
        if count > 1 {
            assert!(
                refused(&|_, p| p.paths[0].siblings[0] = hash(5)),
                "an altered path"
            );
        }
    }
}

/// A leaf is under a range root only as a leaf of a block's event tree:
/// an inner node of an event tree, and a range tree's own leaf (a block's
/// event root), cannot be claimed as a message's leaf... unless it is one.
/// What stops them is that `relay` computes the leaf itself (00 || ...),
/// and a node is 01 || ...: here the verifier alone, shown a claim whose
/// "leaf" is an inner node, accepts the path (it proves the hash is under
/// the root), which is why the claim's leaves are never trusted as leaves
/// by anything but a recomputation.
#[test]
fn a_claimed_leaf_is_only_a_hash_under_the_root() {
    let (claim, proof) = events_case(4, 8, 5, 4, &[0]);
    // The inner node above leaves 0 and 1, claimed as the "leaf" at place
    // 0 of a tree of two.
    let leaves: Vec<Checksum256> = (0..4u32)
        .map(|n| {
            leaf_hash(&Leaf {
                emitter: RELAY,
                key: vec![n as u8],
                value: vec![],
            })
        })
        .collect();
    let inner = merkle_core::root(&leaves[..2]);
    let mut forged_claim = claim.clone();
    forged_claim.leaves = vec![inner];
    let mut forged = proof.clone();
    forged.paths = vec![EventPath {
        event: 0,
        partition: 0,
        count: 2,
        siblings: vec![merkle_core::root(&leaves[2..])],
    }];
    assert_eq!(check_events(&forged_claim, &forged), Ok(()));
    // No message's leaf is that hash: a leaf's hash starts from 00.
    assert_ne!(inner, message_leaf(&hash(1), 0, &[]));
}

/// The commit a producer signs: the byte 39, then the block id, the
/// producer and the key, with no header (the record never changes).
#[test]
fn the_bytes_of_a_commit() {
    let signer = psibase::Claim {
        verifier: [0xc5; 32].into(),
        rawData: vec![0xaa, 0xbb].into(),
    };
    let message = CommitMessage {
        block_id: hash(1),
        producer: account!("prod"),
        signer: signer.clone(),
    };
    let packed = psio::to_pssz(&message);
    assert_eq!(&packed[..32], &hash(1)[..]);
    assert_eq!(&packed[32..40], &account!("prod").value.to_le_bytes());
    let mut signed = vec![39u8];
    signed.extend_from_slice(&packed);
    assert_eq!(
        commit_signing_hash(&hash(1), account!("prod"), &signer),
        psibase::sha256(&signed)
    );
}

#[test]
fn thresholds() {
    for (n, t) in [(1, 1), (2, 2), (3, 3), (4, 3), (7, 5), (13, 9)] {
        assert_eq!(bft_threshold(n), t);
    }
}

fn unhex_json(value: &serde_json::Value) -> Vec<u8> {
    unhex(value.as_str().unwrap()).unwrap()
}

/// The claim of a signer as a capture tells it: the code that checks it
/// by its whole hash, 64 hex digits under `verifier`, and the key.
fn captured_claim(signer: &serde_json::Value) -> psibase::Claim {
    let verifier = signer["verifier"]
        .as_str()
        .expect("the capture names its signer's code by the whole hash");
    psibase::Claim {
        verifier: unhex(verifier)
            .unwrap()
            .try_into()
            .expect("a code's hash is 32 bytes"),
        rawData: unhex_json(&signer["rawData"]).into(),
    }
}

/// A packed header with ONE MORE PLACE at its end, which holds nothing:
/// the size of its fixed part four more, each place it has moved by four,
/// and the new place pointing at the end. Not what packing writes.
fn with_an_empty_place(exact: &[u8]) -> Vec<u8> {
    let word = |at: usize| u32::from_le_bytes(exact[at..at + 4].try_into().unwrap());
    let fixed = word(0) as usize;
    let region = &exact[4..];
    let mut out = ((fixed + 4) as u32).to_le_bytes().to_vec();
    // The members that are not places: the 152 bytes every header has.
    out.extend_from_slice(&region[..152]);
    for place in (152..fixed).step_by(4) {
        out.extend_from_slice(&(word(4 + place) + 4).to_le_bytes());
    }
    out.extend_from_slice(&((region.len() + 4) as u32).to_le_bytes());
    out.extend_from_slice(&region[fixed..]);
    out
}

/// THE NODE'S OWN HEADERS THAT ARE NOT HEADERS
/// (`doc/consensus/vectors/block-header-v2.json`, `refused`: a header with
/// places added). relay refuses each, as a node does. And the way these
/// tests add a place is the node's: it makes the vector `onePlaceEmpty`
/// from the header that vector was made of.
#[test]
fn a_header_that_is_not_exactly_its_packing_is_refused() {
    let vectors: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../doc/consensus/vectors/block-header-v2.json"
    ))
    .unwrap();
    let refused = vectors["refused"].as_array().unwrap();
    assert!(refused.len() >= 10);
    for case in refused {
        let name = case["name"].as_str().unwrap();
        assert!(
            read_header(&unhex(case["of"].as_str().unwrap()).unwrap()).is_some(),
            "{name}: the header it was made of is read"
        );
        assert_eq!(
            read_header(&unhex(case["bytes"].as_str().unwrap()).unwrap()),
            None,
            "{name}"
        );
    }
    let one = refused
        .iter()
        .find(|case| case["name"] == "onePlaceEmpty")
        .unwrap();
    assert_eq!(
        hex(&with_an_empty_place(
            &unhex(one["of"].as_str().unwrap()).unwrap()
        )),
        one["bytes"].as_str().unwrap()
    );
}

/// THE NODE'S OWN BYTES (`doc/consensus/vectors/peer-messages.json`,
/// `bft-proof`: the confirm a live BFT network of four producers carried
/// for one of its blocks, captured from the wire; the capture is made again when the node's forms change, so the block's number is read, not pinned). This crate reads that
/// header to the id the node gives, unpacks that confirm, builds for each
/// commit the bytes the producer signed, and what it then asks the verify
/// service to check is a signature that verifies under the producer's
/// key.
#[test]
// Waits for the capture to be taken again by a Rust node whose packages name code by its
// whole hash: the captured header announces a change of consensus whose claims are of the
// form before that, and the case names each signer's code by an account
// (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "the captured header is one this crate reads")]
fn a_captured_confirm_is_checked_as_the_node_made_it() {
    use k256::ecdsa::signature::hazmat::PrehashVerifier;
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../doc/consensus/vectors/peer-messages.json"
    );
    let vectors: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let case = vectors
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == "bft-proof")
        .unwrap();
    let header = read_header(&unhex_json(&case["header"]))
        .expect("the captured header is one this crate reads");
    assert_eq!(header.id.to_vec(), unhex_json(&case["blockId"]));
    let confirm: BlockConfirm = psio::from_pssz(&unhex_json(&case["auxConsensusData"])).unwrap();
    assert_eq!(
        psio::to_pssz(&confirm),
        unhex_json(&case["auxConsensusData"]),
        "one encoding"
    );
    assert_eq!(
        (confirm.blockNum, confirm.commits.len(), &confirm.aggregate),
        (header.blockNum, 3, &None)
    );
    // (The block captured is one DURING A CHANGE OF PRODUCERS: the set in
    // office and the incoming set both committed it.)
    let incoming = confirm
        .nextCommits
        .clone()
        .expect("the capture is of a block during a change of producers");
    assert_eq!(
        incoming.len(),
        case["nextCommits"].as_array().unwrap().len()
    );

    // The consensus that network had: the three who committed, and a
    // fourth producer.
    let mut producers = Vec::new();
    for (commit, told) in confirm
        .commits
        .iter()
        .zip(case["commits"].as_array().unwrap())
    {
        let signer = captured_claim(&told["signer"]);
        assert_eq!(
            commit.producer.to_string(),
            told["producer"].as_str().unwrap()
        );
        assert_eq!(commit.signature, unhex_json(&told["signature"]));
        // The bytes signed, and their hash.
        let mut signed = vec![COMMIT_TYPE];
        signed.extend_from_slice(&psio::to_pssz(&CommitMessage {
            block_id: header.id,
            producer: commit.producer,
            signer: signer.clone(),
        }));
        assert_eq!(signed, unhex_json(&told["preimage"]));
        assert_eq!(
            commit_signing_hash(&header.id, commit.producer, &signer).to_vec(),
            unhex_json(&told["sha256"])
        );
        producers.push(psibase::Producer {
            name: commit.producer,
            auth: signer,
            finality: None,
        });
    }
    producers.push(psibase::Producer {
        name: account!("zzz"),
        auth: producers[0].auth.clone(),
        finality: None,
    });
    // The incoming set: those who committed for it (a deciding share of
    // a set of that size).
    let mut next = Vec::new();
    for (commit, told) in incoming.iter().zip(case["nextCommits"].as_array().unwrap()) {
        let signer = captured_claim(&told["signer"]);
        assert_eq!(
            commit.producer.to_string(),
            told["producer"].as_str().unwrap()
        );
        assert_eq!(commit.signature, unhex_json(&told["signature"]));
        next.push(psibase::Producer {
            name: commit.producer,
            auth: signer,
            finality: None,
        });
    }
    // Each set's record lists the code its producers' claims name: one
    // code, the checker of the network's secp256k1 keys.
    let of = |producers: Vec<psibase::Producer>| psibase::Consensus {
        services: vec![psibase::BlockHeaderAuthAccount {
            codeNum: account!("verify-k1"),
            codeHash: producers[0].auth.verifier,
            vmType: 0,
            vmVersion: 0,
        }],
        data: psibase::ConsensusData::BftConsensus(psibase::BftConsensus { producers }),
        ..Default::default()
    };
    let consensus = psibase::JointConsensus {
        current: of(producers),
        next: Some(psibase::PendingConsensus {
            consensus: of(next),
            blockNum: header.blockNum,
        }),
    };
    let checks = check_confirm(&consensus, &header, &confirm).unwrap();
    assert_eq!(checks.len(), 3 + incoming.len());
    for check in &checks {
        // The key: the last 33 bytes of the DER SubjectPublicKeyInfo.
        let key = k256::ecdsa::VerifyingKey::from_sec1_bytes(
            &check.claim.rawData[check.claim.rawData.len() - 33..],
        )
        .unwrap();
        let signature = k256::ecdsa::Signature::from_slice(&check.signature).unwrap();
        key.verify_prehash(&check.hash[..], &signature)
            .expect("the captured commit verifies over the bytes this crate builds");
    }

    // Two of four are not a deciding share; a commit out of order, twice,
    // or by a stranger is refused; so is a confirm for another block.
    let refused = |change: &dyn Fn(&mut BlockConfirm)| {
        let mut altered = confirm.clone();
        change(&mut altered);
        check_confirm(&consensus, &header, &altered).is_err()
    };
    assert!(refused(&|c| {
        c.commits.pop();
    }));
    assert!(refused(&|c| c.commits.swap(0, 1)));
    assert!(refused(&|c| c.commits[1] = c.commits[0].clone()));
    assert!(refused(&|c| c.commits[2].producer = account!("stranger")));
    assert!(refused(&|c| c.blockNum += 1));
    // During a change both sets commit: the incoming set's commits left
    // out, or given by another set.
    assert!(refused(&|c| c.nextCommits = None));
    assert!(refused(
        &|c| c.nextCommits = Some(vec![c.commits[2].clone()])
    ));
    assert!(refused(&|c| c.aggregate = Some(Default::default())));
    // A PRODUCER WHOSE CLAIM NAMES NO CODE: the node accepts any bytes as
    // its signature. Such a consensus proves nothing and is refused.
    let mut keyless = consensus.clone();
    if let psibase::ConsensusData::BftConsensus(bft) = &mut keyless.current.data {
        bft.producers[0].auth = Default::default();
    }
    assert_eq!(
        check_confirm(&keyless, &header, &confirm),
        Err("a producer of the chain has no key: its commits are not signed")
    );
    // A crash-tolerant set gives no confirm.
    let mut cft = consensus.clone();
    cft.current.data = psibase::ConsensusData::CftConsensus(psibase::CftConsensus {
        producers: cft.current.data.producers().clone(),
    });
    assert!(check_confirm(&cft, &header, &confirm).is_err());
    // A claim whose code the consensus does not list.
    let mut unnamed = consensus.clone();
    unnamed.current.services.clear();
    assert!(check_confirm(&unnamed, &header, &confirm).is_err());
}

// A CHAIN MADE BY HAND, with real keys: its first block, a change out of
// its crash-tolerant first producer to four BFT producers, a change of one
// of the four, and a checkpoint. Every signature below is made with k256
// and, where a check passes, verified with k256 over the hash the check
// hands the verify service.
mod line {
    use super::*;
    use k256::ecdsa::signature::hazmat::{PrehashSigner, PrehashVerifier};
    use psibase::{
        BftConsensus, BlockHeader, CftConsensus, Claim, Consensus, ConsensusData, JointConsensus,
        PendingConsensus, Producer,
    };

    /// The hash of the code this chain's producers' claims name, and its
    /// records list under the account `verify-k1`. Made up: no code is run
    /// here.
    const K1: Checksum256 = Checksum256([0x11; 32]);

    fn key(seed: u8) -> k256::ecdsa::SigningKey {
        k256::ecdsa::SigningKey::from_slice(&[seed; 32]).unwrap()
    }

    fn claim(seed: u8) -> Claim {
        let mut spki = vec![
            0x30, 0x36, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
            0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x22, 0x00,
        ];
        spki.extend_from_slice(key(seed).verifying_key().to_encoded_point(true).as_bytes());
        Claim {
            verifier: K1,
            rawData: spki.into(),
        }
    }

    fn sign(seed: u8, hash: &Checksum256) -> Vec<u8> {
        let signature: k256::ecdsa::Signature = key(seed).sign_prehash(&hash[..]).unwrap();
        signature
            .normalize_s()
            .unwrap_or(signature)
            .to_bytes()
            .to_vec()
    }

    /// Every signature a check asks for verifies under the key it names.
    fn all_verify(checks: &[SignatureCheck]) -> bool {
        checks.iter().all(|check| {
            let Ok(key) = k256::ecdsa::VerifyingKey::from_sec1_bytes(
                &check.claim.rawData[check.claim.rawData.len() - 33..],
            ) else {
                return false;
            };
            let Ok(signature) = k256::ecdsa::Signature::from_slice(&check.signature) else {
                return false;
            };
            key.verify_prehash(&check.hash[..], &signature).is_ok()
        })
    }

    fn producers(names: &[(&str, u8)]) -> Vec<Producer> {
        let mut all: Vec<Producer> = names
            .iter()
            .map(|(name, seed)| Producer {
                name: AccountNumber::from_exact(name).unwrap(),
                auth: claim(*seed),
                finality: None,
            })
            .collect();
        all.sort_by_key(|producer| producer.name.value);
        all
    }

    fn consensus(data: ConsensusData) -> Consensus {
        Consensus {
            data,
            services: vec![psibase::BlockHeaderAuthAccount {
                codeNum: account!("verify-k1"),
                codeHash: K1,
                vmType: 0,
                vmVersion: 0,
            }],
            ..Default::default()
        }
    }

    fn state(joint: &JointConsensus) -> Checksum256 {
        psibase::sha256(&psio::to_pssz(joint))
    }

    /// The chain: its consensuses, its headers by number, and the seeds
    /// of its producers' keys by name.
    pub struct Chain {
        pub first: Consensus,
        pub four: Consensus,
        pub five: Consensus,
        pub headers: std::collections::BTreeMap<u32, BlockHeader>,
        pub range_root: Checksum256,
    }

    const SEEDS: [(&str, u8); 6] = [
        ("prod", 1),
        ("a", 2),
        ("b", 3),
        ("c", 4),
        ("d", 5),
        ("e", 6),
    ];

    fn seed_of(name: AccountNumber) -> u8 {
        SEEDS
            .iter()
            .find(|(text, _)| AccountNumber::from_exact(text).unwrap() == name)
            .unwrap()
            .1
    }

    impl Chain {
        /// Blocks 2 to 17. Block 2: the first producer `prod`,
        /// crash-tolerant. Block 5 starts and ends the change to a, b, c,
        /// d under BFT. Block 9 starts the change of d for e; it ends at
        /// block 11, whose commitNum is 9. Block 16 is a checkpoint with a
        /// range-root leaf.
        pub fn new() -> Chain {
            let first = consensus(ConsensusData::CftConsensus(CftConsensus {
                producers: producers(&[("prod", 1)]),
            }));
            let four = consensus(ConsensusData::BftConsensus(BftConsensus {
                producers: producers(&[("a", 2), ("b", 3), ("c", 4), ("d", 5)]),
            }));
            let five = consensus(ConsensusData::BftConsensus(BftConsensus {
                producers: producers(&[("a", 2), ("b", 3), ("c", 4), ("e", 6)]),
            }));
            let range_root = hash(700);
            let mut chain = Chain {
                first: first.clone(),
                four: four.clone(),
                five: five.clone(),
                headers: Default::default(),
                range_root,
            };
            let mut previous = [0u8; 32];
            for number in 2..=17u32 {
                let (joint, new, commit, producer) = match number {
                    2 => (
                        JointConsensus {
                            current: Default::default(),
                            next: Some(PendingConsensus {
                                consensus: first.clone(),
                                blockNum: 2,
                            }),
                        },
                        Some(first.clone()),
                        2,
                        "prod",
                    ),
                    3 | 4 => (
                        JointConsensus {
                            current: first.clone(),
                            next: None,
                        },
                        None,
                        number,
                        "prod",
                    ),
                    5 => (
                        JointConsensus {
                            current: first.clone(),
                            next: Some(PendingConsensus {
                                consensus: four.clone(),
                                blockNum: 5,
                            }),
                        },
                        Some(four.clone()),
                        5,
                        "prod",
                    ),
                    6..=8 => (
                        JointConsensus {
                            current: four.clone(),
                            next: None,
                        },
                        None,
                        number - 2,
                        "a",
                    ),
                    9 => (
                        JointConsensus {
                            current: four.clone(),
                            next: Some(PendingConsensus {
                                consensus: five.clone(),
                                blockNum: 9,
                            }),
                        },
                        Some(five.clone()),
                        7,
                        "a",
                    ),
                    10 => (
                        JointConsensus {
                            current: four.clone(),
                            next: Some(PendingConsensus {
                                consensus: five.clone(),
                                blockNum: 9,
                            }),
                        },
                        None,
                        8,
                        "a",
                    ),
                    11 => (
                        JointConsensus {
                            current: four.clone(),
                            next: Some(PendingConsensus {
                                consensus: five.clone(),
                                blockNum: 9,
                            }),
                        },
                        None,
                        9,
                        "a",
                    ),
                    _ => (
                        JointConsensus {
                            current: five.clone(),
                            next: None,
                        },
                        None,
                        number - 2,
                        "a",
                    ),
                };
                let header = BlockHeader {
                    previous: previous.into(),
                    blockNum: number,
                    time: Default::default(),
                    producer: AccountNumber::from_exact(producer).unwrap(),
                    term: 1,
                    commitNum: commit,
                    consensusState: state(&joint),
                    trxHash: hash(number),
                    eventMerkleRoot: if number == 16 {
                        merkle_core::range::range_root_leaf_hash(16, &range_root)
                    } else {
                        [0u8; 32].into()
                    },
                    newConsensus: new,
                    authCode: None,
                    previousDelta: None,
                    deltaSet: None,
                    deploymentRoot: None,
                };
                previous = psibase::block_id(&header).into();
                chain.headers.insert(number, header);
            }
            chain
        }

        pub fn bytes(&self, number: u32) -> Vec<u8> {
            psio::to_pssz(&self.headers[&number])
        }

        pub fn id(&self, number: u32) -> Checksum256 {
            psibase::block_id(&self.headers[&number])
        }

        fn commits(&self, number: u32, set: &Consensus, signers: &[&str]) -> Vec<ProducerConfirm> {
            let mut out: Vec<ProducerConfirm> = signers
                .iter()
                .map(|name| {
                    let producer = set
                        .data
                        .producers()
                        .iter()
                        .find(|producer| producer.name == AccountNumber::from_exact(name).unwrap())
                        .unwrap();
                    ProducerConfirm {
                        producer: producer.name,
                        signature: sign(
                            seed_of(producer.name),
                            &commit_signing_hash(&self.id(number), producer.name, &producer.auth),
                        ),
                    }
                })
                .collect();
            out.sort_by_key(|commit| commit.producer.value);
            out
        }

        /// The change out of the first producer: block 5, proven by its
        /// signature.
        pub fn first_change(&self) -> ProducerChange {
            ProducerChange {
                started: self.bytes(5),
                committed: Vec::new(),
                ended: self.bytes(5),
                confirm: None,
                signature: Some(sign(1, &block_signing_hash(&self.id(5)))),
                finality: None,
            }
        }

        /// The change of d for e: started at 9, ended at 11, proven by the
        /// confirm of block `committed` by three of each set.
        pub fn second_change(&self, committed: u32) -> ProducerChange {
            ProducerChange {
                started: self.bytes(9),
                committed: self.bytes(committed),
                ended: self.bytes(11),
                confirm: Some(BlockConfirm {
                    blockNum: committed,
                    commits: self.commits(committed, &self.four, &["a", "b", "c"]),
                    nextCommits: Some(self.commits(committed, &self.five, &["a", "b", "e"])),
                    aggregate: None,
                    nextAggregate: None,
                }),
                signature: None,
                finality: None,
            }
        }

        pub fn descent(&self) -> (DescentClaim, DescentProof) {
            (
                DescentClaim {
                    chain: self.id(2),
                    consensus: settled(&self.five),
                    changes: 2,
                    anyOneProducer: false,
                    verifiers: vec![Verifier {
                        service: account!("verify-k1"),
                        codeHash: K1,
                    }],
                },
                DescentProof {
                    first: self.bytes(2),
                    changes: vec![self.first_change(), self.second_change(9)],
                },
            )
        }

        /// Checkpoint 16, confirmed at block 17, for a chain that holds
        /// the consensus after `known` changes.
        pub fn checkpoint(&self, known: usize) -> (CheckpointClaim, CheckpointProof) {
            let held = [&self.first, &self.four, &self.five][known];
            let changes: Vec<ProducerChange> =
                [self.first_change(), self.second_change(9)][known..].to_vec();
            (
                CheckpointClaim {
                    chain: self.id(2),
                    fromConsensus: settled(held),
                    toConsensus: settled(&self.five),
                    changes: changes.len() as u32,
                    checkpoint: 16,
                    rangeRoot: self.range_root,
                },
                CheckpointProof {
                    from: if changes.is_empty() {
                        None
                    } else {
                        Some(psio::to_pssz(&JointConsensus {
                            current: held.clone(),
                            next: None,
                        }))
                    },
                    changes,
                    consensus: psio::to_pssz(&JointConsensus {
                        current: self.five.clone(),
                        next: None,
                    }),
                    headers: vec![self.bytes(16), self.bytes(17)],
                    confirm: BlockConfirm {
                        blockNum: 17,
                        commits: self.commits(17, &self.five, &["a", "c", "e"]),
                        nextCommits: None,
                        aggregate: None,
                        nextAggregate: None,
                    },
                    partitionRoots: vec![self.headers[&16].eventMerkleRoot],
                    path: EventPath {
                        event: 0,
                        partition: 0,
                        count: 1,
                        siblings: Vec::new(),
                    },
                },
            )
        }
    }

    fn descends(claim: &DescentClaim, proof: &DescentProof) -> bool {
        check_descent(claim, proof).is_ok_and(|checks| all_verify(&checks))
    }

    fn checkpoints(claim: &CheckpointClaim, proof: &CheckpointProof) -> bool {
        check_checkpoint(claim, proof).is_ok_and(|checks| all_verify(&checks))
    }

    /// A LINE OF DESCENT from the chain id: accepted as it is, with one
    /// block signature and six commits to verify; refused for everything
    /// that is not it.
    #[test]
    fn descent_is_proven_from_the_chain_id() {
        let chain = Chain::new();
        let (claim, proof) = chain.descent();
        let checks = check_descent(&claim, &proof).unwrap();
        assert_eq!(checks.len(), 1 + 3 + 3);
        assert!(all_verify(&checks));
        // The confirm may be of any block the change's last block could
        // have carried the confirm of: from its commitNum (9) to it (11).
        for committed in [9u32, 10, 11] {
            let mut other = proof.clone();
            other.changes[1] = chain.second_change(committed);
            assert!(descends(&claim, &other), "confirm of block {committed}");
        }

        let refused = |change: &dyn Fn(&mut DescentClaim, &mut DescentProof)| {
            let (mut c, mut p) = (claim.clone(), proof.clone());
            change(&mut c, &mut p);
            !descends(&c, &p)
        };
        // Another chain's id; another first block.
        assert!(refused(&|c, _| c.chain = hash(1)));
        assert!(refused(&|_, p| p.first = chain.bytes(3)));
        // A change left out, repeated, or out of order.
        assert!(refused(&|_, p| {
            p.changes.pop();
        }));
        assert!(refused(&|c, p| {
            p.changes.pop();
            c.changes = 1;
        }));
        assert!(refused(&|c, p| {
            p.changes.push(p.changes[1].clone());
            c.changes = 3;
        }));
        assert!(refused(&|_, p| p.changes.swap(0, 1)));
        // Another consensus, kind or verify service claimed.
        assert!(refused(&|c, _| c.consensus = settled(&chain.four)));
        assert!(refused(&|c, _| c.anyOneProducer = true));
        assert!(refused(&|c, _| c.verifiers[0].codeHash = [0x22; 32].into()));
        assert!(refused(&|c, _| c.verifiers.clear()));
        // THE FIRST CHANGE, out of the crash-tolerant producer: a
        // signature by another key, of another block, none, or a confirm
        // in its place.
        assert!(refused(
            &|_, p| p.changes[0].signature = Some(sign(2, &block_signing_hash(&chain.id(5))))
        ));
        assert!(refused(
            &|_, p| p.changes[0].signature = Some(sign(1, &block_signing_hash(&chain.id(4))))
        ));
        assert!(refused(&|_, p| p.changes[0].signature = None));
        assert!(refused(
            &|_, p| p.changes[0].confirm = Some(Default::default())
        ));
        assert!(refused(&|_, p| p.changes[0].committed = chain.bytes(5)));
        // A last header that does not end the change: block 4 does not
        // name it.
        assert!(refused(&|_, p| p.changes[0].ended = chain.bytes(4)));
        // THE SECOND CHANGE, out of a BFT set: without the incoming
        // set's commits; with two of four of either set; with a
        // signature in place of the confirm, or both.
        assert!(refused(&|_, p| p.changes[1]
            .confirm
            .as_mut()
            .unwrap()
            .nextCommits = None));
        assert!(refused(&|_, p| {
            p.changes[1].confirm.as_mut().unwrap().commits.pop();
        }));
        assert!(refused(&|_, p| {
            p.changes[1]
                .confirm
                .as_mut()
                .unwrap()
                .nextCommits
                .as_mut()
                .unwrap()
                .pop();
        }));
        assert!(refused(&|_, p| p.changes[1]
            .confirm
            .as_mut()
            .unwrap()
            .commits[0]
            .signature[5] ^= 1));
        assert!(refused(&|_, p| p.changes[1]
            .confirm
            .as_mut()
            .unwrap()
            .nextCommits
            .as_mut()
            .unwrap()[2]
            .signature[5] ^= 1));
        assert!(refused(&|_, p| p.changes[1].signature = Some(vec![1; 64])));
        assert!(refused(&|_, p| {
            p.changes[1].confirm = None;
            p.changes[1].signature = Some(sign(2, &block_signing_hash(&chain.id(11))));
        }));
        // A confirm of a block before the change, after it, or of a block
        // of the change below what its last block could have confirmed.
        for committed in [8u32, 12] {
            assert!(
                refused(&|_, p| p.changes[1] = chain.second_change(committed)),
                "confirm of block {committed}"
            );
        }
        assert!(
            refused(&|_, p| {
                p.changes[1] = chain.second_change(9);
                p.changes[1].ended = chain.bytes(10);
            }),
            "a last header whose commitNum has not reached the start"
        );
        // The commits of the set in office, signed as the incoming set and
        // the reverse: a producer signs with its key in the set it signs for.
        assert!(refused(&|_, p| {
            let c = p.changes[1].confirm.as_mut().unwrap();
            let next = c.nextCommits.take().unwrap();
            c.nextCommits = Some(std::mem::replace(&mut c.commits, next));
        }));
    }

    /// A PRODUCER WHOSE KEY NAMES NO SERVICE proves nothing: the node
    /// accepts any bytes as its signature. A chain with one cannot be
    /// registered or followed: as the first producer, as a producer a
    /// change puts in office, and in the set that confirms a checkpoint.
    #[test]
    fn a_producer_with_no_key_is_refused_everywhere() {
        let keyless = |consensus: &Consensus, at: usize| {
            let mut altered = consensus.clone();
            match &mut altered.data {
                ConsensusData::CftConsensus(cft) => cft.producers[at].auth = Default::default(),
                ConsensusData::BftConsensus(bft) => bft.producers[at].auth = Default::default(),
            }
            altered
        };
        // The first producer: a chain booted without a block key.
        let first = keyless(&Chain::new().first, 0);
        let mut chain = Chain::new();
        let joint = JointConsensus {
            current: Default::default(),
            next: Some(PendingConsensus {
                consensus: first.clone(),
                blockNum: 2,
            }),
        };
        let mut header = chain.headers[&2].clone();
        header.newConsensus = Some(first.clone());
        header.consensusState = state(&joint);
        chain.headers.insert(2, header);
        let claim = DescentClaim {
            chain: chain.id(2),
            consensus: settled(&first),
            changes: 0,
            anyOneProducer: true,
            verifiers: Vec::new(),
        };
        assert_eq!(
            check_descent(
                &claim,
                &DescentProof {
                    first: chain.bytes(2),
                    changes: Vec::new()
                }
            ),
            Err("a producer of the chain has no key: its blocks are not signed")
        );

        // A producer a change puts in office.
        let chain = Chain::new();
        let four = keyless(&chain.four, 1);
        let mut started = chain.headers[&5].clone();
        started.newConsensus = Some(four.clone());
        started.consensusState = state(&JointConsensus {
            current: chain.first.clone(),
            next: Some(PendingConsensus {
                consensus: four,
                blockNum: 5,
            }),
        });
        let bytes = psio::to_pssz(&started);
        let change = ProducerChange {
            started: bytes.clone(),
            committed: Vec::new(),
            ended: bytes,
            confirm: None,
            signature: Some(sign(1, &block_signing_hash(&psibase::block_id(&started)))),
            finality: None,
        };
        let mut checks = Vec::new();
        assert_eq!(
            check_change(&chain.first, &change, &mut checks),
            Err("a producer of the chain has no key: its blocks are not signed")
        );

        // The set that confirms a checkpoint.
        let (claim, mut proof) = chain.checkpoint(2);
        let five = keyless(&chain.five, 0);
        proof.consensus = psio::to_pssz(&JointConsensus {
            current: five.clone(),
            next: None,
        });
        let mut claim = claim;
        claim.fromConsensus = settled(&five);
        claim.toConsensus = settled(&five);
        assert!(check_checkpoint(&claim, &proof).is_err());
    }

    /// A CHECKPOINT: for a chain that holds the consensus now in office,
    /// and for chains one and two changes behind; refused for everything
    /// that is not it.
    #[test]
    fn a_checkpoint_is_proven_from_the_consensus_held() {
        let chain = Chain::new();
        for (known, signatures) in [(2usize, 3usize), (1, 3 + 6), (0, 3 + 6 + 1)] {
            let (claim, proof) = chain.checkpoint(known);
            let checks = check_checkpoint(&claim, &proof)
                .unwrap_or_else(|why| panic!("{known} changes known: {why}"));
            assert_eq!(checks.len(), signatures, "{known} changes known");
            assert!(all_verify(&checks));
        }
        let (claim, proof) = chain.checkpoint(1);
        let refused = |change: &dyn Fn(&mut CheckpointClaim, &mut CheckpointProof)| {
            let (mut c, mut p) = (claim.clone(), proof.clone());
            change(&mut c, &mut p);
            !checkpoints(&c, &p)
        };
        // The claim: another range root, checkpoint, count of changes, or
        // consensus at either end.
        assert!(refused(&|c, _| c.rangeRoot = hash(1)));
        assert!(refused(&|c, _| c.checkpoint = 17));
        assert!(refused(&|c, _| c.changes = 0));
        assert!(refused(&|c, _| c.changes = 2));
        assert!(refused(&|c, _| c.fromConsensus = settled(&chain.first)));
        assert!(refused(&|c, _| c.toConsensus = settled(&chain.four)));
        // The changes: left out, with or without the consensus they start from.
        assert!(refused(&|_, p| p.changes.clear()));
        assert!(refused(&|_, p| p.from = None));
        assert!(
            refused(&|c, p| {
                p.changes.clear();
                p.from = None;
                c.changes = 0;
            }),
            "the consensus held is not the one that confirmed"
        );
        assert!(refused(&|_, p| p.from =
            Some(psio::to_pssz(&JointConsensus {
                current: chain.five.clone(),
                next: None
            }))));
        // The headers: not from the checkpoint block, not a chain, none.
        assert!(refused(&|_, p| {
            p.headers.remove(0);
        }));
        assert!(refused(&|_, p| p.headers[1] = chain.bytes(15)));
        assert!(refused(&|_, p| p.headers.clear()));
        assert!(
            refused(&|_, p| {
                p.headers.pop();
            }),
            "the confirm is not of the last header"
        );
        let last = proof.headers[1].len() - 1;
        assert!(
            refused(&|_, p| p.headers[1][last] ^= 1),
            "an altered header is another block"
        );
        assert!(
            refused(&|_, p| p.headers[0][40] ^= 1),
            "an altered first header breaks the chain to the confirmed one"
        );
        // The confirm: two of four, a signature of another block, another
        // set's signatures.
        assert!(refused(&|_, p| {
            p.confirm.commits.pop();
        }));
        assert!(refused(&|_, p| p.confirm.commits[0].signature = sign(
            2,
            &commit_signing_hash(&chain.id(16), account!("a"), &claim_of(&chain.five, "a"))
        )));
        assert!(refused(
            &|_, p| p.confirm.nextCommits = Some(p.confirm.commits.clone())
        ));
        assert!(refused(&|_, p| p.consensus =
            psio::to_pssz(&JointConsensus {
                current: chain.four.clone(),
                next: None
            })));
        // The range-root leaf: another place, count, partition.
        assert!(refused(&|_, p| p.path.event = 1));
        assert!(refused(&|_, p| p.path.count = 2));
        assert!(refused(&|_, p| p.path.siblings.push(hash(1))));
        assert!(refused(&|_, p| p.partitionRoots[0] = hash(1)));
        assert!(refused(&|_, p| p.partitionRoots.push(hash(1))));
        assert!(refused(&|_, p| p.path.partition = 1));
        // A block that is not a checkpoint with a leaf: block 15 has no event.
        assert!(refused(&|c, p| {
            c.checkpoint = 15;
            p.headers = vec![chain.bytes(15), chain.bytes(16), chain.bytes(17)];
        }));
    }

    /// A HEADER THAT IS NOT EXACTLY ITS PACKING IS NO HEADER, wherever a
    /// proof carries one: the first block of a descent, a header of a
    /// change of producers, a header of a checkpoint's or a block's proof.
    /// (The same header with one more place at its end that holds
    /// nothing: a reader that skips places reads the same members from
    /// it, and its bytes hash to another id.) The other chain's nodes
    /// refuse such bytes, so no producer signed an id made from them.
    #[test]
    fn a_header_with_a_place_after_its_last_is_refused_in_every_proof() {
        let chain = Chain::new();
        // Read as it is, refused with the place added.
        for number in [2u32, 5, 9, 16, 17] {
            let exact = chain.bytes(number);
            assert!(read_header(&exact).is_some(), "block {number}");
            assert_eq!(
                read_header(&super::with_an_empty_place(&exact)),
                None,
                "block {number}"
            );
        }
        // A descent: its first header; a header of one of its changes.
        let (claim, proof) = chain.descent();
        assert!(descends(&claim, &proof));
        let mut first = proof.clone();
        first.first = super::with_an_empty_place(&first.first);
        assert!(check_descent(&claim, &first).is_err());
        for part in 0..3 {
            let mut changed = proof.clone();
            let change = &mut changed.changes[1];
            let header = match part {
                0 => &mut change.started,
                1 => &mut change.committed,
                _ => &mut change.ended,
            };
            *header = super::with_an_empty_place(header);
            assert!(
                check_descent(&claim, &changed).is_err(),
                "a change's header {part}"
            );
        }
        // A checkpoint's proof, with a change before it: the change's
        // header; the checkpoint block's header; the confirmed one.
        let (claim, proof) = chain.checkpoint(1);
        assert!(checkpoints(&claim, &proof));
        let mut changed = proof.clone();
        changed.changes[0].started = super::with_an_empty_place(&changed.changes[0].started);
        assert!(check_checkpoint(&claim, &changed).is_err());
        for at in 0..2 {
            let mut altered = proof.clone();
            altered.headers[at] = super::with_an_empty_place(&altered.headers[at]);
            assert_eq!(
                check_checkpoint(&claim, &altered),
                Err("a header of the proof is not a block header"),
                "header {at}"
            );
        }
        // A block's proof (the block's own event root, shown final).
        let block_claim = CheckpointClaim {
            rangeRoot: chain.headers[&16].eventMerkleRoot,
            ..claim.clone()
        };
        let block = BlockProof {
            changes: proof.changes.clone(),
            from: proof.from.clone(),
            consensus: proof.consensus.clone(),
            headers: proof.headers.clone(),
            confirm: proof.confirm.clone(),
        };
        assert!(check_block(&block_claim, &block).is_ok_and(|checks| all_verify(&checks)));
        for at in 0..2 {
            let mut altered = block.clone();
            altered.headers[at] = super::with_an_empty_place(&altered.headers[at]);
            assert_eq!(
                check_block(&block_claim, &altered),
                Err("a header of the proof is not a block header"),
                "header {at}"
            );
        }
    }

    fn claim_of(consensus: &Consensus, name: &str) -> Claim {
        consensus
            .data
            .producers()
            .iter()
            .find(|producer| producer.name == AccountNumber::from_exact(name).unwrap())
            .unwrap()
            .auth
            .clone()
    }

    /// A CHECKPOINT DURING A CHANGE OF PRODUCERS is confirmed by both
    /// sets, and the consensus held stays the outgoing one: block 10 as a
    /// "checkpoint" here stands for any block of the joint period.
    #[test]
    fn a_confirm_during_a_change_needs_both_sets() {
        let chain = Chain::new();
        let joint = JointConsensus {
            current: chain.four.clone(),
            next: Some(PendingConsensus {
                consensus: chain.five.clone(),
                blockNum: 9,
            }),
        };
        let header = read_header(&chain.bytes(10)).unwrap();
        let both = BlockConfirm {
            blockNum: 10,
            commits: chain.commits(10, &chain.four, &["a", "b", "d"]),
            nextCommits: Some(chain.commits(10, &chain.five, &["b", "c", "e"])),
            aggregate: None,
            nextAggregate: None,
        };
        let checks = check_confirm(&joint, &header, &both).unwrap();
        assert_eq!(checks.len(), 6);
        assert!(all_verify(&checks));
        let mut outgoing_only = both.clone();
        outgoing_only.nextCommits = None;
        assert_eq!(
            check_confirm(&joint, &header, &outgoing_only),
            Err("during a change of producers the incoming set must have committed as well")
        );
        // d is of the outgoing set only: its commit does not count for the incoming one.
        let mut wrong_set = both.clone();
        wrong_set.nextCommits = Some(chain.commits(10, &chain.four, &["a", "b", "d"]));
        assert!(check_confirm(&joint, &header, &wrong_set).is_err());
    }

    /// THAT A CHANGE'S LAST BLOCK BECAME FINAL, where a proof carries it:
    /// a confirm of that block by both sets, or of a later block by the
    /// new set with the headers between. Present and wrong, it refuses
    /// the proof; absent, the change is accepted without it.
    #[test]
    fn a_changes_last_block_shown_final_is_checked() {
        let chain = Chain::new();
        let accepted = |finality: Option<ChangeFinality>| {
            let mut change = chain.second_change(9);
            change.finality = finality;
            let mut checks = Vec::new();
            check_change(&chain.four, &change, &mut checks).is_ok() && all_verify(&checks)
        };
        let both = BlockConfirm {
            blockNum: 11,
            commits: chain.commits(11, &chain.four, &["a", "b", "c"]),
            nextCommits: Some(chain.commits(11, &chain.five, &["a", "c", "e"])),
            aggregate: None,
            nextAggregate: None,
        };
        let later = BlockConfirm {
            blockNum: 13,
            commits: chain.commits(13, &chain.five, &["a", "b", "e"]),
            nextCommits: None,
            aggregate: None,
            nextAggregate: None,
        };
        assert!(accepted(None));
        assert!(accepted(Some(ChangeFinality {
            blockNum: 11,
            headers: Vec::new(),
            confirm: both.clone()
        })));
        assert!(accepted(Some(ChangeFinality {
            blockNum: 13,
            headers: vec![chain.bytes(12), chain.bytes(13)],
            confirm: later.clone()
        })));
        // The last block's confirm by one set only; with headers.
        let mut one_set = both.clone();
        one_set.nextCommits = None;
        assert!(!accepted(Some(ChangeFinality {
            blockNum: 11,
            headers: Vec::new(),
            confirm: one_set
        })));
        assert!(!accepted(Some(ChangeFinality {
            blockNum: 11,
            headers: vec![chain.bytes(12)],
            confirm: both.clone()
        })));
        // A later block: a header missing, out of order, not from the last
        // block; the confirm by the old set; of another block.
        assert!(!accepted(Some(ChangeFinality {
            blockNum: 13,
            headers: vec![chain.bytes(13)],
            confirm: later.clone()
        })));
        assert!(!accepted(Some(ChangeFinality {
            blockNum: 13,
            headers: vec![chain.bytes(13), chain.bytes(12)],
            confirm: later.clone()
        })));
        assert!(!accepted(Some(ChangeFinality {
            blockNum: 14,
            headers: vec![chain.bytes(13), chain.bytes(14)],
            confirm: BlockConfirm {
                blockNum: 14,
                commits: chain.commits(14, &chain.five, &["a", "b", "e"]),
                nextCommits: None,
                aggregate: None,
                nextAggregate: None
            }
        })));
        let old_set = BlockConfirm {
            blockNum: 13,
            commits: chain.commits(13, &chain.four, &["a", "b", "d"]),
            nextCommits: None,
            aggregate: None,
            nextAggregate: None,
        };
        assert!(!accepted(Some(ChangeFinality {
            blockNum: 13,
            headers: vec![chain.bytes(12), chain.bytes(13)],
            confirm: old_set
        })));
        assert!(!accepted(Some(ChangeFinality {
            blockNum: 12,
            headers: vec![chain.bytes(12)],
            confirm: later
        })));
        // A block before the last one.
        assert!(!accepted(Some(ChangeFinality {
            blockNum: 10,
            headers: Vec::new(),
            confirm: both
        })));
    }

    /// A PRODUCER'S CHECKER IS FOUND BY THE HASH ITS CLAIM NAMES, IN ITS
    /// OWN RECORD'S LIST (doc/consensus/claims-build.md, 5.6, place 4;
    /// test 26 of 5.10). Each signature is handed on with the producer's
    /// claim, whose 32 bytes name the code that checks it. The record's
    /// list is asked for that hash, all of it, and for no account. A
    /// claim whose hash the list lacks fails the proof.
    #[test]
    fn a_producers_checker_is_found_by_hash_in_its_own_record() {
        const LACKS: &str = "a producer's key names a verify service the consensus does not";
        let chain = Chain::new();
        let header = read_header(&chain.bytes(7)).unwrap();
        let other: Checksum256 = [0x22; 32].into();
        let entry = |account: &str, hash: Checksum256| psibase::BlockHeaderAuthAccount {
            codeNum: AccountNumber::from_exact(account).unwrap(),
            codeHash: hash,
            vmType: 0,
            vmVersion: 0,
        };
        let with_list = |of: &Consensus, services: Vec<psibase::BlockHeaderAuthAccount>| {
            let mut record = of.clone();
            record.services = services;
            record
        };
        // The set a, b, c, d, with the claims of c and d under the other
        // code, and the list given.
        let set = |services: Vec<psibase::BlockHeaderAuthAccount>| {
            let mut set = with_list(&chain.four, services);
            if let ConsensusData::BftConsensus(bft) = &mut set.data {
                for producer in &mut bft.producers {
                    if producer.name == account!("c") || producer.name == account!("d") {
                        producer.auth.verifier = other;
                    }
                }
            }
            set
        };
        // What a confirm of block 7 by a, b and c under a set asks for.
        let asked = |set: &Consensus| {
            let confirm = BlockConfirm {
                blockNum: 7,
                commits: chain.commits(7, set, &["a", "b", "c"]),
                nextCommits: None,
                aggregate: None,
                nextAggregate: None,
            };
            check_confirm(
                &JointConsensus {
                    current: set.clone(),
                    next: None,
                },
                &header,
                &confirm,
            )
        };
        let key_of = |seed: u8| claim(seed).rawData.to_vec();

        // TWO CODES IN ONE RECORD: each signature goes to the code its
        // producer's claim names, and verifies over the bytes that hold
        // that claim.
        let both = set(vec![entry("verify-k1", K1), entry("other-k1", other)]);
        let checks = asked(&both).unwrap();
        let mut named: Vec<(Vec<u8>, Checksum256)> = checks
            .iter()
            .map(|check| (check.claim.rawData.to_vec(), check.claim.verifier))
            .collect();
        named.sort();
        let mut expected = vec![(key_of(2), K1), (key_of(3), K1), (key_of(4), other)];
        expected.sort();
        assert_eq!(named, expected);
        assert!(all_verify(&checks));

        // THE LIST LACKS THE HASH A CLAIM NAMES: it has no entry for it;
        // it has the account with other code; it has a hash that only
        // begins like it; it has the hash as code of another kind.
        let mut alike = other;
        alike[8..].fill(0);
        let mut another_kind = entry("other-k1", other);
        another_kind.vmType = 1;
        for lacking in [
            vec![entry("verify-k1", K1)],
            vec![entry("verify-k1", K1), entry("other-k1", [0x33; 32].into())],
            vec![entry("verify-k1", K1), entry("other-k1", alike)],
            vec![entry("verify-k1", K1), another_kind],
            // (here the code of a and b is the one the list lacks)
            vec![entry("verify-k1", other)],
            Vec::new(),
        ] {
            let set = set(lacking);
            assert_eq!(asked(&set), Err(LACKS));
            assert_eq!(key_services(&set), Err(LACKS));
        }

        // THE ACCOUNT OF AN ENTRY IS NOT ASKED: the two codes under other
        // accounts are found all the same.
        let renamed = set(vec![entry("x", other), entry("y", K1)]);
        assert_eq!(asked(&renamed).map(|checks| checks.len()), Ok(3));

        // `key_services` gives the entry of each code the claims name: its
        // account and the hash, in order of account.
        let in_order = |mut pairs: Vec<(AccountNumber, Checksum256)>| {
            pairs.sort_by_key(|(name, _)| name.value);
            pairs
        };
        assert_eq!(
            key_services(&both),
            Ok(in_order(vec![
                (account!("verify-k1"), K1),
                (account!("other-k1"), other)
            ]))
        );
        assert_eq!(
            key_services(&renamed),
            Ok(in_order(vec![(account!("x"), other), (account!("y"), K1)]))
        );

        // A CHANGE OUT OF A CRASH-TOLERANT SET is proven by one block
        // signature, and its checker is found the same way: in the list
        // of the set that signs, by the hash its producer's claim names.
        let out_of = |first: &Consensus, four: &Consensus| {
            let mut started = chain.headers[&5].clone();
            started.newConsensus = Some(four.clone());
            started.consensusState = state(&JointConsensus {
                current: first.clone(),
                next: Some(PendingConsensus {
                    consensus: four.clone(),
                    blockNum: 5,
                }),
            });
            let bytes = psio::to_pssz(&started);
            let change = ProducerChange {
                started: bytes.clone(),
                committed: Vec::new(),
                ended: bytes,
                confirm: None,
                signature: Some(sign(1, &block_signing_hash(&psibase::block_id(&started)))),
                finality: None,
            };
            let mut checks = Vec::new();
            check_change(first, &change, &mut checks).map(|_| checks)
        };
        let checks = out_of(&chain.first, &chain.four).unwrap();
        assert_eq!(
            checks.iter().map(|check| &check.claim).collect::<Vec<_>>(),
            vec![&claim(1)]
        );
        assert!(all_verify(&checks));
        let mut alike = K1;
        alike[8..].fill(0);
        for lacking in [vec![entry("verify-k1", alike)], Vec::new()] {
            assert_eq!(
                out_of(&with_list(&chain.first, lacking), &chain.four),
                Err(LACKS)
            );
        }
        let moved = vec![entry("x", K1)];
        assert_eq!(
            out_of(
                &with_list(&chain.first, moved.clone()),
                &with_list(&chain.four, moved)
            )
            .map(|checks| checks.len()),
            Ok(1)
        );
    }
}

/// A CLAIM'S DIGEST is over the variant's bytes, which begin with the
/// kind: never over the bare claim. And a transaction carries a claim
/// only as a claim with exactly those 32 bytes as its data.
#[test]
fn a_claim_is_the_digest_of_its_variant() {
    let checkpoint = CheckpointClaim {
        chain: [1; 32].into(),
        fromConsensus: [2; 32].into(),
        toConsensus: [2; 32].into(),
        changes: 0,
        checkpoint: 128,
        rangeRoot: [3; 32].into(),
    };
    let events = EventsClaim {
        chain: [1; 32].into(),
        checkpoint: 128,
        rangeRoot: [3; 32].into(),
        leaves: vec![[4; 32].into()],
    };
    let descent = DescentClaim {
        chain: [1; 32].into(),
        consensus: [2; 32].into(),
        changes: 1,
        anyOneProducer: false,
        verifiers: Vec::new(),
    };
    let claims = [
        RelayClaim::Checkpoint(checkpoint.clone()),
        RelayClaim::Events(events),
        RelayClaim::Descent(descent),
    ];
    // The kind is the first byte hashed.
    let kinds: Vec<u8> = claims.iter().map(|claim| psio::to_pssz(claim)[0]).collect();
    assert_eq!(kinds, vec![0, 1, 2]);
    let claim = &claims[0];
    assert_eq!(claim.digest(), psibase::sha256(&psio::to_pssz(claim)));
    assert_ne!(
        claim.digest(),
        psibase::sha256(&psio::to_pssz(&checkpoint)),
        "not the hash of the bare claim"
    );
    // (Which code a carried claim names: the test after this one.)
    let held: Checksum256 = [0x5a; 32].into();
    let carried = claim.to_claim(&held);
    assert_eq!(carried.rawData[..], claim.digest()[..]);

    assert!(claim.is_among(&[claims[1].to_claim(&held), carried.clone()], &held));
    assert!(!claim.is_among(&[], &held));
    assert!(!claim.is_among(
        &[claims[1].to_claim(&held), claims[2].to_claim(&held)],
        &held
    ));
    // The claim's own bytes, or the digest with a byte more.
    assert!(!claim.is_among(
        &[psibase::Claim {
            verifier: held,
            rawData: psio::to_pssz(claim).into()
        }],
        &held
    ));
    let mut longer = carried.rawData.to_vec();
    longer.push(0);
    assert!(!claim.is_among(
        &[psibase::Claim {
            verifier: held,
            rawData: longer.into()
        }],
        &held
    ));
    // What goes beside the transaction holds the claim and reads back.
    let proof = RelayProof::Events(EventsProof::default());
    let packed = ClaimProof::pack(&claims[1], &proof);
    let read: ClaimProof = psio::from_pssz(&packed).unwrap();
    assert_eq!(
        (read.claim.digest(), read.proof),
        (claims[1].digest(), proof)
    );
}

/// A RELAY CLAIM NAMES THE CODE IT IS GIVEN (doc/consensus/claims-build.md,
/// 5.6, places 1 and 2; test 25 of 5.10). Whoever forms the transaction
/// hands `to_claim` the hash of the code the account `verify-rly` holds on
/// the receiving chain, and the chain service asks `is_among` under the
/// hash that account holds when it asks. All 32 bytes count, and no
/// account is in the claim.
#[test]
fn a_relay_claim_names_the_code_it_is_given() {
    let claim = RelayClaim::Events(EventsClaim {
        chain: [1; 32].into(),
        checkpoint: 128,
        rangeRoot: [3; 32].into(),
        leaves: vec![[4; 32].into()],
    });
    let held: Checksum256 = [0x5a; 32].into();
    let carried = claim.to_claim(&held);
    assert_eq!(
        carried,
        psibase::Claim {
            verifier: held,
            rawData: claim.digest().to_vec().into()
        }
    );
    assert!(claim.is_among(&[carried.clone()], &held));

    // THE ACCOUNT'S CODE WAS REPLACED SINCE THE CLAIM WAS FORMED: the
    // service asks under the hash held now, and the claim is not among.
    let replaced: Checksum256 = [0x5b; 32].into();
    assert!(!claim.is_among(&[carried.clone()], &replaced));
    // The same digest under other code than the code asked under, alone
    // and beside the claim that is among.
    let under_another = claim.to_claim(&replaced);
    assert!(!claim.is_among(&[under_another.clone()], &held));
    assert!(claim.is_among(&[under_another, carried.clone()], &held));

    // A HASH THAT ONLY BEGINS LIKE THE ONE HELD, in the claim or in the
    // question; and one that differs from it in its last byte alone.
    let mut alike = held;
    alike[8..].fill(0);
    assert!(!claim.is_among(&[claim.to_claim(&alike)], &held));
    assert!(!claim.is_among(&[carried.clone()], &alike));
    let mut at_the_end = held;
    at_the_end[31] ^= 1;
    assert!(!claim.is_among(&[claim.to_claim(&at_the_end)], &held));
    assert!(!claim.is_among(&[carried], &at_the_end));
}

/// WHICH CHANNEL A PROOF IS MADE FOR: the one named, before the one the
/// service declared, before the one the chain endorsed; none of them:
/// nothing.
#[test]
fn a_proof_is_made_for_the_named_then_the_declared_then_the_endorsed_channel() {
    let (named, declared, endorsed) = (hash(1), hash(2), hash(3));
    assert_eq!(
        channel_to_prove_for(Some(named), Some(declared), Some(endorsed)),
        Some(named)
    );
    assert_eq!(
        channel_to_prove_for(None, Some(declared), Some(endorsed)),
        Some(declared)
    );
    assert_eq!(
        channel_to_prove_for(None, None, Some(endorsed)),
        Some(endorsed)
    );
    assert_eq!(channel_to_prove_for(None, None, None), None);
}

/// EVERY CASE OF THE HEADER'S VECTORS (doc/consensus/vectors/
/// block-header-v2.json) through what this crate does with a header: the
/// bytes a proof carries are `hashed`; the id read from them is the
/// block's id (the hash of those bytes as they are, the 00 of an absent
/// `authCode` before a `previousDelta` included); and the members read
/// are the header's, whatever places follow the fixed members.
#[test]
fn the_header_vectors_are_read_as_carried() {
    let vectors: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../doc/consensus/vectors/block-header-v2.json"
    ))
    .unwrap();
    for case in vectors["deploymentCases"].as_array().unwrap() {
        let hashed = unhex(case["hashed"].as_str().unwrap()).unwrap();
        let read = read_header(&hashed).unwrap();
        assert_eq!(hex(&read.id[..]), case["id"].as_str().unwrap());
        assert_eq!(
            hex(&read.deploymentRoot.unwrap()[..]),
            case["deploymentRoot"].as_str().unwrap()
        );
    }
    let cases = vectors["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 7);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let hashed = unhex(case["hashed"].as_str().unwrap()).unwrap();
        let id = unhex32(case["id"].as_str().unwrap()).unwrap();
        let read = read_header(&hashed).unwrap_or_else(|| panic!("{name}: not read"));
        assert_eq!(read.id, id, "{name}");
        let members = &case["members"];
        assert_eq!(
            read.blockNum as u64,
            members["blockNum"].as_u64().unwrap(),
            "{name}"
        );
        assert_eq!(
            hex(&read.previous[..]),
            members["previous"].as_str().unwrap(),
            "{name}"
        );
        assert_eq!(
            hex(&read.consensusState[..]),
            members["consensusState"].as_str().unwrap(),
            "{name}"
        );
        assert_eq!(
            hex(&read.eventMerkleRoot[..]),
            members["eventMerkleRoot"].as_str().unwrap(),
            "{name}"
        );
        assert_eq!(
            read.commitNum as u64,
            members["commitNum"].as_u64().unwrap(),
            "{name}"
        );
        assert_eq!(
            read.producer.to_string(),
            members["producer"].as_str().unwrap(),
            "{name}"
        );
        // The node's own rule gives the same bytes and the same id.
        assert_eq!(
            psibase::header_without_auth_code(&hashed).unwrap().as_ref(),
            hashed.as_slice(),
            "{name}: hashed is the bytes hashed"
        );
        assert_eq!(
            psibase::packed_header_block_id(&hashed).unwrap(),
            id,
            "{name}"
        );
        // What this crate decodes of a header (the new producers) decodes.
        let full: BlockHeader =
            psio::from_pssz(&hashed).unwrap_or_else(|_| panic!("{name}: does not decode"));
        assert_eq!(
            full.newConsensus.is_some(),
            case["hasNewConsensus"].as_bool().unwrap(),
            "{name}"
        );
        assert_eq!(
            full.previousDelta.is_some(),
            case["hasPreviousDelta"].as_bool().unwrap(),
            "{name}"
        );
        // A header WITH its authCode is not what a proof carries: its
        // bytes hash to another id.
        if case["hasAuthCode"].as_bool().unwrap() {
            let with_code = unhex(case["header"].as_str().unwrap()).unwrap();
            assert_ne!(read_header(&with_code).unwrap().id, id, "{name}");
        }
    }
}
