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
    AccountNumber, Block, BlockHeader, BlockInfo, BlockTime, Checksum256, DeltaAttestRow,
    DeltaCommit, DeltaCommitRow, DeltaSetRef, ProducerChangeBlocks, StateDeltaRef,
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
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../doc/consensus/vectors/delta-attest.json")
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
        previous: [1; 32].into(),
        blockNum: 300,
        time: BlockTime::from_ticks(77),
        producer: account("alice"),
        term: 3,
        commitNum: 298,
        consensusState: [2; 32].into(),
        trxHash: [3; 32].into(),
        eventMerkleRoot: [4; 32].into(),
        newConsensus: None,
        authCode: None,
        previousDelta: delta.then(|| StateDeltaRef {
            id: [5; 32].into(),
            size: 99,
        }),
        deltaSet: set.then(|| DeltaSetRef {
            through: 255,
            id: set_id(),
        }),
        deploymentRoot: None,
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

/// A packed commit with one more place after `proof`, holding `place`:
/// not the packing of any commit (L2 of doc/consensus/header-v2.md).
fn commit_with_place(commit: &DeltaCommit, place: &[u8]) -> Vec<u8> {
    let packed = psio::to_pssz(commit);
    // the size of the fixed part (4), producer, through, commit (44), the
    // offset of proof (4), proof
    assert_eq!(packed[..4], 48u32.to_le_bytes());
    let proof = &packed[4 + 48..];
    let mut out = 52u32.to_le_bytes().to_vec();
    out.extend_from_slice(&packed[4..4 + 44]);
    out.extend_from_slice(&52u32.to_le_bytes());
    out.extend_from_slice(&(52 + proof.len() as u32).to_le_bytes());
    out.extend_from_slice(proof);
    out.extend_from_slice(place);
    out
}

/// The forms of `notExact`: (what, the commit's bytes). By hand.
fn not_exact_commits() -> Vec<(&'static str, Vec<u8>)> {
    let one = commit("alice", 255, &[9, 8, 7]);
    vec![
        (
            "the commit of `commit` with a second place after proof that holds nothing",
            commit_with_place(&one, &[]),
        ),
        (
            "the same with a second place that holds the byte 2a",
            commit_with_place(&one, &[0x2a]),
        ),
    ]
}

/// A list of one commit, given the commit's bytes.
fn list_of(commit: &[u8]) -> Vec<u8> {
    let mut out = 4u32.to_le_bytes().to_vec();
    out.extend_from_slice(commit);
    out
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
                "id": hex(&BlockInfo::new(h).blockId[..]),
            })
        })
        .collect();
    let blocks: Vec<Value> = [
        (false, vec![one.clone()]),
        (true, vec![one.clone(), two.clone()]),
        (true, vec![]),
    ]
    .iter()
    .map(|(failed, commits)| {
        let b = block(*failed, commits);
        json!({
            "failedEvents": b.failedEvents.as_ref().map(|r| hex(r)),
            "deltaCommits": b.deltaCommits.as_ref().map(|c| hex(&psio::to_pssz(c))),
            "leaves": psibase::transaction_tree_leaves(&b)
                .unwrap()
                .iter()
                .map(|leaf| hex(&leaf[..]))
                .collect::<Vec<_>>(),
            "executionRoot": psibase::execution_root(&b)
                .unwrap()
                .map_or(String::new(), |root| hex(root.as_bytes())),
            "trxHash": hex(&b.header.trxHash[..]),
            "block": hex(&psio::to_pssz(&b)),
            "stored": hex(&psibase::to_stored_with(&b, None)),
        })
    })
    .collect();
    let attest = DeltaAttestRow {
        revealed: Some(DeltaSetRef {
            through: 511,
            id: psibase::sha256(b"the next delta set"),
        }),
        revealedAt: 520,
        attested: Some(DeltaSetRef {
            through,
            id: set_id(),
        }),
        attestedAt: 300,
        changes: vec![ProducerChangeBlocks {
            first: 300,
            last: 302,
        }],
    };
    let row = DeltaCommitRow {
        producer: one.producer,
        through,
        commit: one.commit,
    };
    json!({
        "commit": {
            "set": hex(&set_id()[..]),
            "producer": "alice",
            "producerNumber": account("alice").value.to_string(),
            "through": through,
            "hash": hex(&hash[..]),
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
        // L2 of doc/consensus/header-v2.md: bytes are a commit only if
        // they are exactly the packing of the commit read from them. Each
        // form: the commit's bytes; message 48 with it; a block's part of
        // commits with it alone (`deltaCommits`), and the stored row of a
        // block that has that part. Every one is refused: the message is
        // dropped, the row is not a stored block. A reader that skips
        // places it does not know reads the commit of `commit` from each.
        "notExact": not_exact_commits().into_iter().map(|(what, bytes)| {
            let part = list_of(&bytes);
            let mut frame = vec![48u8];
            frame.extend_from_slice(&4u32.to_le_bytes());
            frame.extend_from_slice(&4u32.to_le_bytes());
            frame.extend_from_slice(&bytes);
            let mut row = psibase::to_stored_with(&block(false, &[]), None);
            row.extend_from_slice(&[0, 1]);
            row.extend_from_slice(&(part.len() as u32).to_le_bytes());
            row.extend_from_slice(&part);
            json!({"what": what, "commit": hex(&bytes), "message": hex(&frame), "deltaCommits": hex(&part), "stored": hex(&row)})
        }).collect::<Vec<_>>(),
        "notExactWhy": {"message": "refused as malformed", "stored": NOT_STORED_WHY[1]},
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
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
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
    assert_eq!(bytes(&c["hash"]), psibase::sha256(&hashed)[..]);
    let signed = bytes(&c["signed"]);
    assert_eq!(signed.len(), 60);
    assert_eq!(&signed[..16], b"psibase.dcommit\0");
    let packed: DeltaCommit = psio::from_pssz(&bytes(&c["packed"])).unwrap();
    assert_eq!(
        (packed.producer, packed.through, packed.commit.to_vec()),
        (producer, through, bytes(&c["hash"]))
    );

    // a header: read back, and its id is the hash of `hashed`
    for case in file["headers"].as_array().unwrap() {
        let packed = bytes(&case["header"]);
        let header: BlockHeader = psio::from_pssz(&packed).unwrap();
        assert_eq!(
            header.deltaSet.is_some(),
            case["deltaSet"].as_bool().unwrap()
        );
        assert_eq!(
            header.previousDelta.is_some(),
            case["previousDelta"].as_bool().unwrap()
        );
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
        // By the rule, written out (doc/consensus/block-sections.md,
        // section 2): a leaf for the record of failed events, then one
        // for the commits; one leaf is the root, two are under one node.
        let mut leaves = Vec::new();
        if !case["failedEvents"].is_null() {
            let record = bytes(&case["failedEvents"]);
            leaves.push(psibase::sha256(&[&[0x02][..], &record].concat()).to_vec());
        }
        if !case["deltaCommits"].is_null() {
            let packed = bytes(&case["deltaCommits"]);
            leaves.push(psibase::sha256(&[&[0x03][..], &packed].concat()).to_vec());
        }
        assert!(block.transactions.is_empty());
        let listed: Vec<Vec<u8>> = case["leaves"]
            .as_array()
            .unwrap()
            .iter()
            .map(&bytes)
            .collect();
        assert_eq!(listed, leaves);
        let root = match &leaves[..] {
            [one] => one.clone(),
            [left, right] => psibase::sha256(
                &[
                    &[0x01][..],
                    &block.header.previous[..],
                    &[1, 0, 0, 0, 0, 0, 0, 0],
                    left,
                    right,
                ]
                .concat(),
            )[..16]
                .to_vec(),
            _ => panic!("one section or two"),
        };
        assert_eq!(bytes(&case["executionRoot"]), root);
        assert_eq!(
            psibase::sha256(&[&root[..], &block.proofHash[..]].concat()).to_vec(),
            bytes(&case["trxHash"])
        );
        assert_eq!(block.header.trxHash.to_vec(), bytes(&case["trxHash"]));
        assert_eq!(
            psibase::from_stored(&bytes(&case["stored"])).unwrap(),
            block
        );
        assert_eq!(
            psibase::to_stored_with(&block, None),
            bytes(&case["stored"])
        );
        let mut without = block.clone();
        if without.deltaCommits.take().is_some() {
            assert!(!psibase::body_matches_header(&without));
        }
        hashes.push(bytes(&case["executionRoot"]));
    }
    assert_ne!(hashes[0], hashes[1]);
    let not_stored = file["notStored"].as_array().unwrap();
    assert_eq!(not_stored.len(), NOT_STORED_WHY.len());
    for (row, why) in not_stored.iter().zip(NOT_STORED_WHY) {
        assert_eq!(
            psibase::from_stored(&bytes(row)).err().map(|e| e.0),
            Some(why),
            "{row}"
        );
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
    // what is not exactly a packed commit
    let exact = bytes(&file["commit"]["packed"]);
    let commit: DeltaCommit = psibase::exact_pssz(&exact).unwrap();
    let forms = file["notExact"].as_array().unwrap();
    assert_eq!(forms.len(), 2);
    for form in forms {
        let what = form["what"].as_str().unwrap();
        let raw = bytes(&form["commit"]);
        // a reader that skips reads the same commit from other bytes
        assert_eq!(
            psio::from_pssz::<DeltaCommit>(&raw).unwrap(),
            commit,
            "{what}"
        );
        assert_ne!(raw, exact, "{what}");
        assert!(psibase::exact_pssz::<DeltaCommit>(&raw).is_err(), "{what}");
        assert!(
            psibase::exact_pssz::<Vec<DeltaCommit>>(&bytes(&form["deltaCommits"])).is_err(),
            "{what}"
        );
        assert!(
            psio::from_pssz::<Vec<DeltaCommit>>(&bytes(&form["deltaCommits"])).is_ok(),
            "{what}"
        );
        // the message is refused
        let frame = bytes(&form["message"]);
        assert_eq!(frame[0], 48);
        assert!(
            matches!(
                psinode_net::decode_frame(&frame),
                Err(psinode_net::DecodeError::Malformed { type_: 48, .. })
            ),
            "{what}"
        );
        // the same frame with the commit as it is packed is the message
        let mut good = frame[..9].to_vec();
        good.extend_from_slice(&exact);
        assert_eq!(good, bytes(&file["messages"]["deltaCommit"]), "{what}");
        // the stored row is refused
        assert_eq!(
            psibase::from_stored(&bytes(&form["stored"]))
                .err()
                .map(|e| e.0),
            Some(NOT_STORED_WHY[1]),
            "{what}"
        );
    }
    // a commits part too short for a table of offsets, or with a table
    // that is not one (section 9, the forms of a list of no entries)
    for tail in [
        &[0u8, 1, 1, 0, 0, 0, 0][..],
        &[0, 1, 2, 0, 0, 0, 4, 0],
        &[0, 1, 3, 0, 0, 0, 4, 0, 0],
        &[0, 1, 4, 0, 0, 0, 2, 0, 0, 0],
        &[0, 1, 4, 0, 0, 0, 8, 0, 0, 0],
    ] {
        let mut row = psibase::to_stored_with(&block(false, &[]), None);
        row.extend_from_slice(tail);
        assert_eq!(
            psibase::from_stored(&row).err().map(|e| e.0),
            Some(NOT_STORED_WHY[1]),
            "{tail:?}"
        );
    }
    assert_eq!(file["notExactWhy"]["stored"], NOT_STORED_WHY[1]);
    assert_eq!(bytes(&file["native"]["commitKey"]).len(), 15);
    assert_eq!(bytes(&file["native"]["attestKey"]), [0, 26, 0]);
}
