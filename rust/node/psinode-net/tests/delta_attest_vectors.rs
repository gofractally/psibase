//! `doc/consensus/vectors/delta-attest.json`: the packed forms of
//! attesting a delta set (`doc/consensus/delta-set-attestation.md`,
//! section 3): the commit hash and what a commit's proof signs, the packed
//! `DeltaCommit` and `DeltaSetRef`, a header with `deltaSet` (its bytes,
//! the bytes its id is the hash of, its id), blocks with `deltaCommits`
//! (their hashes and their rows in the block log), the keys and rows of
//! `native`, and the two messages between producers.
//!
//! This test makes the file (`PSIBASE_WRITE_DELTA_ATTEST_VECTORS=1`) and
//! holds the code to it.

use psibase::{
    AccountNumber, Block, BlockHeader, BlockInfo, BlockTime, Checksum256, DeltaAttestRow, DeltaCommit, DeltaCommitRow, DeltaSetRef,
    ProducerChangeBlocks, StateDeltaRef,
};
use psinode_net::{DeltaCommitMessage, DeltaRevealMessage, Message};
use serde_json::{json, Value};

/// Written here, not read from the node: why each row of `notStored` is
/// refused.
const NOT_STORED_WHY: [&str; 4] = [
    "it has bytes after its last part",
    "its part of commits to delta sets is not a list of commits",
    "it has bytes after its last part",
    "its part of commits to delta sets is an empty list",
];

fn path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../doc/consensus/vectors/delta-attest.json")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

fn set_id() -> Checksum256 {
    psibase::sha256(b"a delta set")
}

fn commit(producer: &str, through: u32, proof: &[u8]) -> DeltaCommit {
    DeltaCommit {
        producer: account(producer),
        through,
        commit: psibase::delta_commit_hash(&set_id(), account(producer), through),
        proof: proof.to_vec(),
    }
}

fn header(delta: bool, set: bool) -> BlockHeader {
    BlockHeader {
        previous: [1; 32],
        blockNum: 300,
        time: BlockTime::from_ticks(77_000_000),
        producer: account("alice"),
        term: 3,
        commitNum: 298,
        consensusState: [2; 32],
        trxHash: [3; 32],
        eventMerkleRoot: [4; 32],
        newConsensus: None,
        authCode: None,
        previousDelta: delta.then(|| StateDeltaRef { id: [5; 32], size: 99 }),
        deltaSet: set.then(|| DeltaSetRef { through: 255, id: set_id() }),
    }
}

fn block(failed: bool, commits: &[DeltaCommit]) -> Block {
    let mut block = Block {
        header: header(true, false),
        proofs: Some(Vec::new()),
        failedEvents: failed.then(|| vec![1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        deltaCommits: (!commits.is_empty()).then(|| commits.to_vec()),
        ..Default::default()
    };
    block.proofHash = psibase::proof_hash(&[]);
    block.header.trxHash = psibase::trx_hash(&block).unwrap();
    block
}

fn made() -> Value {
    let through = 255u32;
    let hash = psibase::delta_commit_hash(&set_id(), account("alice"), through);
    let one = commit("alice", through, &[9, 8, 7]);
    let two = commit("bob", through, &[]);
    let headers: Vec<Value> = [(false, true), (true, true), (true, false)]
        .iter()
        .map(|(delta, set)| {
            let h = header(*delta, *set);
            let packed = psio::to_pssz(&h);
            json!({
                "previousDelta": delta,
                "deltaSet": set,
                "header": hex(&packed),
                "hashed": hex(&psibase::header_without_auth_code(&packed).unwrap()),
                "id": hex(&BlockInfo::new(h).blockId),
            })
        })
        .collect();
    let blocks: Vec<Value> = [(false, vec![one.clone()]), (true, vec![one.clone(), two.clone()]), (true, vec![])]
        .iter()
        .map(|(failed, commits)| {
            let b = block(*failed, commits);
            json!({
                "failedEvents": b.failedEvents.as_ref().map(|r| hex(r)),
                "deltaCommits": b.deltaCommits.as_ref().map(|c| hex(&psio::to_pssz(c))),
                "executionHash": hex(&psibase::execution_hash(&b).unwrap()),
                "trxHash": hex(&b.header.trxHash),
                "block": hex(&psio::to_pssz(&b)),
                "stored": hex(&psibase::to_stored_with(&b, None)),
            })
        })
        .collect();
    let attest = DeltaAttestRow {
        revealed: Some(DeltaSetRef { through: 511, id: psibase::sha256(b"the next delta set") }),
        revealedAt: 520,
        attested: Some(DeltaSetRef { through, id: set_id() }),
        attestedAt: 300,
        changes: vec![ProducerChangeBlocks { first: 300, last: 302 }],
    };
    let row = DeltaCommitRow {
        producer: one.producer,
        through,
        commit: one.commit,
    };
    json!({
        "commit": {
            "set": hex(&set_id()),
            "producer": "alice",
            "producerNumber": account("alice").value.to_string(),
            "through": through,
            "hash": hex(&hash),
            "signed": hex(&psibase::delta_commit_signed(account("alice"), through, &hash)),
            "packed": hex(&psio::to_pssz(&one)),
            "proof": hex(&one.proof),
        },
        "deltaSetRef": hex(&psio::to_pssz(&DeltaSetRef { through, id: set_id() })),
        "headers": headers,
        "blocks": blocks,
        "notStored": [
            // `00` for the failed events and nothing after it
            hex(&{ let mut row = psibase::to_stored_with(&block(false, &[]), None); row.push(0); row }),
            // a part of commits that is not a list: four bytes, 00 00 00 00
            hex(&{ let mut row = psibase::to_stored_with(&block(false, &[]), None); row.extend_from_slice(&[0, 1, 4, 0, 0, 0, 0, 0, 0, 0]); row }),
            // bytes after the commits
            hex(&{ let mut row = psibase::to_stored_with(&block(false, &[one.clone()]), None); row.push(0); row }),
            // an empty list of commits: the part is there (01) and has no byte
            hex(&{ let mut row = psibase::to_stored_with(&block(false, &[]), None); row.extend_from_slice(&[0, 1, 0, 0, 0, 0]); row }),
        ],
        // Why each of `notStored` is refused, in its order: the words
        // after "not a stored block: " (not consensus; that each is
        // refused is).
        "notStoredWhy": NOT_STORED_WHY,
        "native": {
            "commitKey": hex(&psio::to_key(&psibase::delta_commit_key(through, account("alice")))),
            "commitRow": hex(&psio::to_pssz(&row)),
            "attestKey": hex(&psio::to_key(&psibase::delta_attest_key())),
            "attestRow": hex(&psio::to_pssz(&attest)),
        },
        "messages": {
            "deltaCommit": hex(&Message::DeltaCommit(DeltaCommitMessage { commit: one.clone() }).encode()),
            "deltaReveal": hex(&Message::DeltaReveal(DeltaRevealMessage { through, id: set_id() }).encode()),
        },
    })
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
}

#[test]
fn attesting_a_delta_set_is_packed_as_the_vectors_say() {
    if std::env::var_os("PSIBASE_WRITE_DELTA_ATTEST_VECTORS").is_some() {
        let mut text = serde_json::to_string_pretty(&made()).unwrap();
        text.push('\n');
        std::fs::write(path(), text).unwrap();
    }
    let file: Value = serde_json::from_str(&std::fs::read_to_string(path()).unwrap()).unwrap();
    // what this code makes is the file
    assert_eq!(file, made());
    let bytes = |v: &Value| unhex(v.as_str().unwrap());

    // the commit hash, from the file's own members
    let c = &file["commit"];
    let set: Checksum256 = bytes(&c["set"]).try_into().unwrap();
    let producer = account(c["producer"].as_str().unwrap());
    let through = c["through"].as_u64().unwrap() as u32;
    let mut hashed = set.to_vec();
    hashed.extend_from_slice(&producer.value.to_le_bytes());
    hashed.extend_from_slice(&through.to_le_bytes());
    assert_eq!(bytes(&c["hash"]), psibase::sha256(&hashed));
    let signed = bytes(&c["signed"]);
    assert_eq!(signed.len(), 60);
    assert_eq!(&signed[..16], b"psibase.dcommit\0");
    let packed: DeltaCommit = psio::from_pssz(&bytes(&c["packed"])).unwrap();
    assert_eq!((packed.producer, packed.through, packed.commit.to_vec()), (producer, through, bytes(&c["hash"])));

    // a header: read back, and its id is the hash of `hashed`
    for case in file["headers"].as_array().unwrap() {
        let packed = bytes(&case["header"]);
        let header: BlockHeader = psio::from_pssz(&packed).unwrap();
        assert_eq!(header.deltaSet.is_some(), case["deltaSet"].as_bool().unwrap());
        assert_eq!(header.previousDelta.is_some(), case["previousDelta"].as_bool().unwrap());
        assert_eq!(psio::to_pssz(&header), packed);
        // (no authCode: the id is the hash of the header as it is)
        assert_eq!(bytes(&case["hashed"]), packed);
        assert_eq!(bytes(&case["id"])[4..], psibase::sha256(&packed)[4..]);
    }
    // a header without deltaSet has the bytes it had before the member existed
    let with = bytes(&file["headers"][1]["header"]);
    let without = bytes(&file["headers"][2]["header"]);
    assert_eq!(with.len(), without.len() + 4 + 36);

    // a block: its row is read back as the block, and the commits are in its hash
    let mut hashes = Vec::new();
    for case in file["blocks"].as_array().unwrap() {
        let block: Block = psio::from_pssz(&bytes(&case["block"])).unwrap();
        assert!(psibase::body_matches_header(&block));
        assert_eq!(psibase::from_stored(&bytes(&case["stored"])).unwrap(), block);
        assert_eq!(psibase::to_stored_with(&block, None), bytes(&case["stored"]));
        let mut without = block.clone();
        if without.deltaCommits.take().is_some() {
            assert!(!psibase::body_matches_header(&without));
        }
        hashes.push(bytes(&case["executionHash"]));
    }
    assert_ne!(hashes[0], hashes[1]);
    let not_stored = file["notStored"].as_array().unwrap();
    assert_eq!(not_stored.len(), NOT_STORED_WHY.len());
    for (row, why) in not_stored.iter().zip(NOT_STORED_WHY) {
        assert_eq!(psibase::from_stored(&bytes(row)).err().map(|e| e.0), Some(why), "{row}");
    }

    // the messages
    for (name, type_) in [("deltaCommit", 48u8), ("deltaReveal", 49u8)] {
        let frame = bytes(&file["messages"][name]);
        assert_eq!(frame[0], type_);
        match psinode_net::decode_frame(&frame).unwrap() {
            psinode_net::Frame::Native(message) => assert_eq!(message.encode(), frame),
            _ => panic!("{name} is not a native message"),
        }
    }
    assert_eq!(bytes(&file["native"]["commitKey"]).len(), 15);
    assert_eq!(bytes(&file["native"]["attestKey"]), [0, 26, 0]);
}
