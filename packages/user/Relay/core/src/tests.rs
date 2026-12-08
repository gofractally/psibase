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
        trxMerkleRoot: hash(3),
        eventMerkleRoot: hash(4),
        newConsensus: None,
        authCode: None,
    };
    let with_consensus = BlockHeader { newConsensus: Some(Default::default()), ..plain.clone() };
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
    expected.extend_from_slice(&to);
    expected.extend_from_slice(&0x0102030405060708u64.to_le_bytes());
    assert_eq!(key, expected);
    let message = Message { fromChain: hash(8), toChain: to, seq: 0x0102030405060708, fromService: account!("alice"), toService: account!("bob"), payload: vec![1, 2, 3] };
    let bytes = psio::to_pssz(&message);
    assert_eq!(psio::from_pssz::<Message>(&bytes).unwrap(), message);
    assert_eq!(message_leaf(&to, message.seq, &bytes), leaf_hash(&Leaf { emitter: RELAY, key, value: bytes }));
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
    let header = BlockHeader { blockNum: 7, previous: hash(1), ..Default::default() };
    let typed = Typed { consensus: Default::default(), headers: vec![header.clone(), header.clone()] };
    let carried = Carried { consensus: psio::to_pssz(&typed.consensus), headers: vec![psio::to_pssz(&header), psio::to_pssz(&header)] };
    assert_eq!(psio::to_pssz(&typed), psio::to_pssz(&carried));
}

/// One block with `count` events in a range of `length` blocks, and the
/// claim and proof for the events at `places`.
fn events_case(length: u32, checkpoint: u32, block: u32, count: u32, places: &[u32]) -> (EventsClaim, EventsProof) {
    let leaves: Vec<Checksum256> = (0..count).map(|n| leaf_hash(&Leaf { emitter: RELAY, key: vec![n as u8], value: vec![] })).collect();
    let block_root = merkle_core::root(&leaves);
    let mut range: Vec<Checksum256> = vec![[0u8; 32]; length as usize];
    let place = (block - (checkpoint - length)) as usize;
    range[place] = block_root;
    range[0] = if place == 0 { block_root } else { hash(77) };
    let claim = EventsClaim { chain: hash(1), checkpoint, rangeRoot: range_root(&range), leaves: places.iter().map(|p| leaves[*p as usize]).collect() };
    let proof = EventsProof {
        block,
        siblings: range_path(&range, place).unwrap(),
        partitionRoots: vec![block_root],
        paths: places.iter().map(|p| EventPath { event: *p as u16, partition: 0, count, siblings: merkle_core::path(&leaves, *p as usize).unwrap() }).collect(),
    };
    (claim, proof)
}

/// AN EVENTS PROOF: accepted as built; refused for every alteration.
#[test]
fn an_events_proof_is_checked_against_its_claim() {
    for (length, checkpoint, block, count, places) in [(4u32, 8u32, 5u32, 1u32, vec![0u32]), (128, 256, 255, 5, vec![0, 4, 2]), (128, 128, 2, 3, vec![1]), (2, 6, 4, 9, vec![8])] {
        let (claim, proof) = events_case(length, checkpoint, block, count, &places);
        assert_eq!(check_events(&claim, &proof), Ok(()));
        let refused = |change: &dyn Fn(&mut EventsClaim, &mut EventsProof)| {
            let (mut c, mut p) = (claim.clone(), proof.clone());
            change(&mut c, &mut p);
            check_events(&c, &p).is_err()
        };
        assert!(refused(&|c, _| c.leaves[0] = hash(5)), "another leaf");
        assert!(refused(&|c, _| c.rangeRoot = hash(5)), "another range root");
        assert!(refused(&|c, _| c.checkpoint += length), "another checkpoint");
        assert!(refused(&|c, _| c.checkpoint += 1), "a checkpoint that is not one");
        assert!(refused(&|c, _| c.leaves.clear()), "no leaf");
        assert!(refused(&|c, _| c.leaves.push(hash(5))), "a leaf without a path");
        assert!(refused(&|_, p| p.block ^= 1), "another block of the range");
        assert!(refused(&|_, p| p.block = checkpoint), "a block past the range");
        assert!(refused(&|_, p| p.siblings[0] = hash(5)), "an altered range path");
        assert!(refused(&|_, p| { p.siblings.pop(); }), "a shorter range path");
        assert!(refused(&|_, p| p.siblings.push(hash(5))), "a longer range path");
        assert!(refused(&|_, p| p.partitionRoots[0] = hash(5)), "another partition root");
        assert!(refused(&|_, p| p.partitionRoots.push(hash(5))), "a second partition");
        assert!(refused(&|_, p| p.paths[0].partition = 1), "another partition");
        assert!(refused(&|_, p| p.paths[0].count += 1 + count), "another count");
        assert!(refused(&|_, p| p.paths[0].siblings.push(hash(5))), "a longer path");
        if count > 1 {
            assert!(refused(&|_, p| p.paths[0].siblings[0] = hash(5)), "an altered path");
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
    let leaves: Vec<Checksum256> = (0..4u32).map(|n| leaf_hash(&Leaf { emitter: RELAY, key: vec![n as u8], value: vec![] })).collect();
    let inner = merkle_core::root(&leaves[..2]);
    let mut forged_claim = claim.clone();
    forged_claim.leaves = vec![inner];
    let mut forged = proof.clone();
    forged.paths = vec![EventPath { event: 0, partition: 0, count: 2, siblings: vec![merkle_core::root(&leaves[2..])] }];
    assert_eq!(check_events(&forged_claim, &forged), Ok(()));
    // No message's leaf is that hash: a leaf's hash starts from 00.
    assert_ne!(inner, message_leaf(&hash(1), 0, &[]));
}

/// The commit a producer signs: the byte 39, then the block id, the
/// producer and the key, with no header (the record never changes).
#[test]
fn the_bytes_of_a_commit() {
    let signer = psibase::Claim { service: account!("verify-k1"), rawData: vec![0xaa, 0xbb].into() };
    let message = CommitMessage { block_id: hash(1), producer: account!("prod"), signer: signer.clone() };
    let packed = psio::to_pssz(&message);
    assert_eq!(&packed[..32], &hash(1));
    assert_eq!(&packed[32..40], &account!("prod").value.to_le_bytes());
    let mut signed = vec![39u8];
    signed.extend_from_slice(&packed);
    assert_eq!(commit_signing_hash(&hash(1), account!("prod"), &signer), psibase::sha256(&signed));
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

/// THE NODE'S OWN BYTES (`doc/consensus/vectors/peer-messages.json`,
/// `bft-proof`: the confirm a live BFT network of four producers carried
/// for its block 21, captured from the wire). This crate reads that
/// header to the id the node gives, unpacks that confirm, builds for each
/// commit the bytes the producer signed, and what it then asks the verify
/// service to check is a signature that verifies under the producer's
/// key.
#[test]
fn a_captured_confirm_is_checked_as_the_node_made_it() {
    use k256::ecdsa::signature::hazmat::PrehashVerifier;
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../../doc/consensus/vectors/peer-messages.json");
    let vectors: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let case = vectors.as_array().unwrap().iter().find(|case| case["name"] == "bft-proof").unwrap();
    let header = read_header(&unhex_json(&case["header"])).unwrap();
    assert_eq!(header.id.to_vec(), unhex_json(&case["blockId"]));
    assert_eq!(header.blockNum, 21);
    let confirm: BlockConfirm = psio::from_pssz(&unhex_json(&case["auxConsensusData"])).unwrap();
    assert_eq!(psio::to_pssz(&confirm), unhex_json(&case["auxConsensusData"]), "one encoding");
    assert_eq!((confirm.blockNum, confirm.commits.len(), &confirm.nextCommits, &confirm.aggregate), (21, 3, &None, &None));

    // The consensus that network had: the three who committed, and a
    // fourth producer.
    let mut producers = Vec::new();
    for (commit, told) in confirm.commits.iter().zip(case["commits"].as_array().unwrap()) {
        let signer = psibase::Claim { service: AccountNumber::from_exact(told["signer"]["service"].as_str().unwrap()).unwrap(), rawData: unhex_json(&told["signer"]["rawData"]).into() };
        assert_eq!(commit.producer.to_string(), told["producer"].as_str().unwrap());
        assert_eq!(commit.signature, unhex_json(&told["signature"]));
        // The bytes signed, and their hash.
        let mut signed = vec![COMMIT_TYPE];
        signed.extend_from_slice(&psio::to_pssz(&CommitMessage { block_id: header.id, producer: commit.producer, signer: signer.clone() }));
        assert_eq!(signed, unhex_json(&told["preimage"]));
        assert_eq!(commit_signing_hash(&header.id, commit.producer, &signer).to_vec(), unhex_json(&told["sha256"]));
        producers.push(psibase::Producer { name: commit.producer, auth: signer, finality: None });
    }
    producers.push(psibase::Producer { name: account!("zzz"), auth: producers[0].auth.clone(), finality: None });
    let consensus = psibase::JointConsensus {
        current: psibase::Consensus {
            data: psibase::ConsensusData::BftConsensus(psibase::BftConsensus { producers }),
            services: vec![psibase::BlockHeaderAuthAccount { codeNum: account!("verify-k1"), codeHash: [1; 32], vmType: 0, vmVersion: 0 }],
            ..Default::default()
        },
        next: None,
    };
    let checks = check_confirm(&consensus, &header, &confirm).unwrap();
    assert_eq!(checks.len(), 3);
    for check in &checks {
        // The key: the last 33 bytes of the DER SubjectPublicKeyInfo.
        let key = k256::ecdsa::VerifyingKey::from_sec1_bytes(&check.claim.rawData[check.claim.rawData.len() - 33..]).unwrap();
        let signature = k256::ecdsa::Signature::from_slice(&check.signature).unwrap();
        key.verify_prehash(&check.hash, &signature).expect("the captured commit verifies over the bytes this crate builds");
    }

    // Two of four are not a deciding share; a commit out of order, twice,
    // or by a stranger is refused; so is a confirm for another block.
    let refused = |change: &dyn Fn(&mut BlockConfirm)| {
        let mut altered = confirm.clone();
        change(&mut altered);
        check_confirm(&consensus, &header, &altered).is_err()
    };
    assert!(refused(&|c| { c.commits.pop(); }));
    assert!(refused(&|c| c.commits.swap(0, 1)));
    assert!(refused(&|c| c.commits[1] = c.commits[0].clone()));
    assert!(refused(&|c| c.commits[2].producer = account!("stranger")));
    assert!(refused(&|c| c.blockNum = 22));
    assert!(refused(&|c| c.nextCommits = Some(c.commits.clone())));
    assert!(refused(&|c| c.aggregate = Some(Default::default())));
    // A PRODUCER WHOSE KEY NAMES NO SERVICE: the node accepts any bytes as
    // its signature. Such a consensus proves nothing and is refused.
    let mut keyless = consensus.clone();
    if let psibase::ConsensusData::BftConsensus(bft) = &mut keyless.current.data {
        bft.producers[0].auth = Default::default();
    }
    assert_eq!(check_confirm(&keyless, &header, &confirm), Err("a producer of the chain has no key: its commits are not signed"));
    // A crash-tolerant set gives no confirm.
    let mut cft = consensus.clone();
    cft.current.data = psibase::ConsensusData::CftConsensus(psibase::CftConsensus { producers: cft.current.data.producers().clone() });
    assert!(check_confirm(&cft, &header, &confirm).is_err());
    // A key whose verify service the consensus does not name.
    let mut unnamed = consensus.clone();
    unnamed.current.services.clear();
    assert!(check_confirm(&unnamed, &header, &confirm).is_err());
}
