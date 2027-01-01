//! `doc/consensus/vectors/block-sections.json`: a block's three sections,
//! the tree and the hash of them its header holds, the block with and
//! without its proofs section, and the first message of a connection,
//! which says which of the two a node takes
//! (`doc/consensus/block-sections.md`).
//!
//! The file is made here from fixed values:
//!
//! ```sh
//! PSIBASE_WRITE_BLOCK_SECTIONS_VECTORS=1 cargo test --offline --locked --release -p psinode-net --test block_sections
//! ```
//!
//! Without the variable the test reads the file: it builds every block
//! again from the members that list what is in it, by the definition
//! written out below (not by the node's functions), and then requires the
//! node's functions to agree.
#![allow(non_snake_case)]

use psibase::{
    block_id, body_matches_header, execution_root, proof_hash, sha256, trx_hash, AccountNumber,
    Action, Block, BlockHashes, BlockHeader, BlockTime, Claim, MethodNumber, SignedBlock,
    SignedTransaction, Tapos, Transaction,
};
use psinode_net::{BlockMessage, InitMessage, Message};
use serde_json::{json, Value};

fn path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../doc/consensus/vectors/block-sections.json")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "odd hex length");
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap()
}

/// A transaction with `claims` claims; the bytes in it are of no meaning.
fn transaction(n: u8, claims: usize) -> Vec<u8> {
    psio::to_pssz(&Transaction {
        tapos: Tapos {
            expiration: psibase::TimePointSec::from_ticks(1_800_000_000 + i64::from(n)),
            flags: 0,
            refBlockIndex: 4,
            claimBudget: 0x0201,
        },
        actions: vec![Action {
            sender: account("alice"),
            service: account("tokens"),
            method: MethodNumber::from("credit"),
            rawData: vec![n; usize::from(n)],
        }],
        claims: (0..claims)
            .map(|i| Claim {
                verifier: [0x5c; 32].into(),
                rawData: vec![0xc0 + i as u8; 3],
            })
            .collect(),
    })
}

/// What a block of the file is made of: for each transaction its packed
/// bytes, its subjective data and its proofs.
type Parts = Vec<(Vec<u8>, Vec<Vec<u8>>, Vec<Vec<u8>>)>;

fn cases() -> Vec<(&'static str, Parts)> {
    vec![
        ("no transactions", vec![]),
        (
            "one transaction",
            vec![(
                transaction(1, 1),
                vec![vec![0x51, 0x52]],
                vec![vec![0xa1; 5]],
            )],
        ),
        (
            "several transactions",
            vec![
                // neither subjective data nor proofs
                (transaction(2, 0), vec![], vec![]),
                // two proofs, one of them empty
                (
                    transaction(3, 2),
                    vec![vec![0x61]],
                    vec![vec![0xb1; 4], vec![]],
                ),
                // subjective data with an empty item
                (
                    transaction(4, 1),
                    vec![vec![], vec![0x71, 0x72, 0x73]],
                    vec![vec![0xc1; 2]],
                ),
            ],
        ),
        (
            // The block that boots a chain: block 2, with no block before
            // it. Its transactions have no claims, so no proofs, and its
            // sections are sections like any other's.
            FIRST,
            vec![
                (transaction(5, 0), vec![], vec![]),
                (transaction(6, 0), vec![], vec![]),
            ],
        ),
    ]
}

const FIRST: &str = "the first block";

/// What a producer signs for a block: four bytes and the block's id.
fn signed_bytes(id: &[u8; 32]) -> Vec<u8> {
    let mut bytes = vec![0x00, 0xce, 0xa8, 0x42];
    bytes.extend_from_slice(id);
    bytes
}

// The definition, written out (block-sections.md, section 2).
fn le32(n: usize) -> [u8; 4] {
    (n as u32).to_le_bytes()
}
fn list(out: &mut Vec<u8>, items: &[Vec<u8>]) {
    out.extend_from_slice(&le32(items.len()));
    for item in items {
        out.extend_from_slice(&le32(item.len()));
        out.extend_from_slice(item);
    }
}
/// The leaf of a transaction:
/// `SHA-256( 00 ‖ id ‖ SHA-256( list(S) ) )`, the id the SHA-256 of the
/// packed transaction.
fn leaf(transaction: &[u8], subjective: &[Vec<u8>]) -> [u8; 32] {
    let mut listed = Vec::new();
    list(&mut listed, subjective);
    let mut bytes = vec![0x00];
    bytes.extend_from_slice(&sha256(transaction)[..]);
    bytes.extend_from_slice(&sha256(&listed)[..]);
    sha256(&bytes).into()
}
/// The leaf of the record of failed events: `SHA-256( 02 ‖ F )`.
fn record_leaf(record: &[u8]) -> [u8; 32] {
    sha256(&[&[0x02][..], record].concat()).into()
}
/// The tree over the leaves `[a, b)` of the block after `previous`: the
/// leaf where it is one; else, with `k` the largest power of two smaller
/// than `b - a`, the first 16 bytes of
/// `SHA-256( 01 ‖ previous ‖ le32(level) ‖ le32(index) ‖ left ‖ right )`,
/// `left` the tree over `[a, a+k)`, `right` the tree over `[a+k, b)`,
/// `level = log2(k) + 1`, `index = a / 2^level`.
fn tree(previous: &[u8; 32], leaves: &[[u8; 32]], a: usize, b: usize) -> Vec<u8> {
    if b - a == 1 {
        return leaves[a].to_vec();
    }
    let mut k = 1;
    while 2 * k < b - a {
        k *= 2;
    }
    let level = k.trailing_zeros() as usize + 1;
    let mut bytes = vec![0x01];
    bytes.extend_from_slice(previous);
    bytes.extend_from_slice(&le32(level));
    bytes.extend_from_slice(&le32(a >> level));
    bytes.extend_from_slice(&tree(previous, leaves, a, a + k));
    bytes.extend_from_slice(&tree(previous, leaves, a + k, b));
    sha256(&bytes)[..16].to_vec()
}
/// `executionRoot`: no bytes for no leaf, the leaf for one, the top node
/// for more.
fn root(previous: &[u8; 32], leaves: &[[u8; 32]]) -> Vec<u8> {
    if leaves.is_empty() {
        Vec::new()
    } else {
        tree(previous, leaves, 0, leaves.len())
    }
}
/// The leaves of the transactions, and what the proof hash is of.
fn preimages(parts: &Parts) -> (Vec<[u8; 32]>, Vec<u8>) {
    let (mut leaves, mut proof) = (Vec::new(), Vec::new());
    for (transaction, subjective, proofs) in parts {
        leaves.push(leaf(transaction, subjective));
        list(&mut proof, proofs);
    }
    (leaves, proof)
}

/// `trxHash`: the SHA-256 of the root as it is (0, 32 or 16 bytes) and
/// the proof hash.
fn both(root: &[u8], proof: &[u8; 32]) -> [u8; 32] {
    let mut bytes = root.to_vec();
    bytes.extend_from_slice(proof);
    sha256(&bytes).into()
}

fn previous_of(name: &str) -> [u8; 32] {
    if name == FIRST {
        [0; 32]
    } else {
        let mut id = sha256(b"psibase block sections vector");
        id[..4].copy_from_slice(&4u32.to_be_bytes());
        id.into()
    }
}

fn block_of(name: &str, parts: &Parts) -> SignedBlock {
    let (leaves, proof) = preimages(parts);
    let first = name == FIRST;
    let header = BlockHeader {
        previous: previous_of(name).into(),
        blockNum: if first { 2 } else { 5 },
        time: BlockTime::from_ticks(1_800_000_000),
        producer: account("prod"),
        term: if first { 0 } else { 3 },
        commitNum: if first { 0 } else { 4 },
        consensusState: sha256(b"psibase block sections vector consensus"),
        trxHash: both(&root(&previous_of(name), &leaves), &sha256(&proof)).into(),
        eventMerkleRoot: [0; 32].into(),
        newConsensus: None,
        authCode: None,
        previousDelta: None,
        deltaSet: None,
        deploymentRoot: None,
    };
    SignedBlock {
        block: Block {
            header,
            transactions: parts
                .iter()
                .map(|p| psio::pssz::Nested::unchecked(p.0.clone()))
                .collect(),
            subjectiveData: parts.iter().map(|p| p.1.clone()).collect(),
            proofHash: sha256(&proof),
            proofs: Some(parts.iter().map(|p| p.2.clone()).collect()),
            failedEvents: None,
            deltaCommits: None,
        },
        signature: vec![0x5b; 6],
        auxConsensusData: None,
    }
}

fn hexes(items: &[Vec<u8>]) -> Value {
    Value::Array(items.iter().map(|i| Value::String(hex(i))).collect())
}

fn made() -> Value {
    let blocks: Vec<Value> = cases()
        .into_iter()
        .map(|(name, parts)| {
            let signed = block_of(name, &parts);
            let (leaves, proof) = preimages(&parts);
            let stripped = SignedBlock {
                block: signed.block.clone().without_proofs(),
                ..signed.clone()
            };
            let header = &signed.block.header;
            json!({
                "name": name,
                "transactions": parts.iter().map(|(transaction, subjective, proofs)| json!({
                    "transaction": hex(transaction),
                    "id": hex(&sha256(transaction)[..]),
                    "subjectiveData": hexes(subjective),
                    "proofs": hexes(proofs),
                })).collect::<Vec<_>>(),
                "leaves": leaves.iter().map(|leaf| hex(leaf)).collect::<Vec<_>>(),
                "executionRoot": hex(&root(&header.previous, &leaves)),
                "proofPreimage": hex(&proof),
                "proofHash": hex(&signed.block.proofHash[..]),
                "trxHash": hex(&header.trxHash[..]),
                "previous": hex(&header.previous[..]),
                "blockNum": header.blockNum,
                "time": header.time.ticks().to_string(),
                "producer": header.producer.to_string(),
                "term": header.term,
                "commitNum": header.commitNum,
                "consensusState": hex(&header.consensusState[..]),
                "header": hex(&psio::to_pssz(header)),
                "blockId": hex(&block_id(header)[..]),
                "signedBytes": hex(&signed_bytes(&block_id(header))),
                "signature": hex(&signed.signature),
                "block": hex(&psio::to_pssz(&signed.block)),
                "blockWithoutProofs": hex(&psio::to_pssz(&stripped.block)),
                "signedBlock": hex(&psio::to_pssz(&signed)),
                "signedBlockWithoutProofs": hex(&psio::to_pssz(&stripped)),
                // The block log's row with nothing compressed (section 11)
                "storedPlain": hex(&psibase::to_stored_with(&signed.block, None)),
                "storedPlainWithoutProofs": hex(&psibase::to_stored_with(&stripped.block, None)),
            })
        })
        .collect();
    let init: Vec<Value> = [(true, true), (true, false), (false, true), (false, false)]
        .into_iter()
        .map(|(proofs, compressed)| {
            let message = Message::Init(InitMessage {
                version: 2,
                proofs,
                compressed,
            });
            json!({
                "version": 2,
                "proofs": proofs,
                "compressed": compressed,
                "frame": hex(&message.encode()),
                "log": message.to_log_string(),
            })
        })
        .collect();
    // A block whose transactions and subjective data deflate: the row as
    // this library writes it (another writer's bytes may differ).
    let repeating: Parts = (0..24u8)
        .map(|i| {
            (
                transaction(40, 1),
                vec![vec![i % 3; 8], vec![]],
                vec![vec![0xd0 + (i % 16); 64]],
            )
        })
        .collect();
    let repeating = block_of("a block that deflates", &repeating).block;
    let row = psibase::to_stored(&repeating);
    let plain = psibase::to_stored_with(&repeating, None);
    let stored = json!({
        "block": hex(&psio::to_pssz(&repeating)),
        "row": hex(&row),
        "rowPlain": hex(&plain),
    });
    let mut cut = row.clone();
    cut.pop();
    let mut longer = row.clone();
    longer.push(0);
    let mut other_form = row.clone();
    other_form[0] = 0;
    let not_stored = json!([
        { "why": "the block as it was stored before, its PSSZ", "row": hex(&psio::to_pssz(&repeating)) },
        { "why": "cut short", "row": hex(&cut) },
        { "why": "a byte after the last part", "row": hex(&longer) },
        { "why": "another form", "row": hex(&other_form) },
        { "why": "empty", "row": "" },
    ]);
    // The same block as a peer that asked for compressed blocks is sent
    // it (section 12), and as any other peer is.
    let signed = SignedBlock {
        block: repeating.clone(),
        signature: vec![0x51; 64],
        auxConsensusData: None,
    };
    let parts = |row: &[u8]| {
        Message::BlockParts(psinode_net::BlockPartsMessage {
            block: row.to_vec(),
            signature: signed.signature.clone(),
            auxConsensusData: signed.auxConsensusData.clone(),
        })
    };
    let said: usize = psibase::stored_parts(&row)
        .unwrap()
        .iter()
        .map(|(_, n)| n)
        .sum();
    // The transactions part says it inflates to 4 GiB less one.
    let mut bomb = row.clone();
    let at = 1 + 4 + psibase::stored_header_bytes(&row).unwrap().len() + 32;
    assert_eq!(bomb[at], psibase::PART_DEFLATE);
    bomb[at + 1..at + 5].copy_from_slice(&u32::MAX.to_le_bytes());
    // It says one byte more than its stream holds.
    let mut one_more = row.clone();
    let n = u32::from_le_bytes(row[at + 1..at + 5].try_into().unwrap());
    one_more[at + 1..at + 5].copy_from_slice(&(n + 1).to_le_bytes());
    let block_parts = json!({
        "signedBlock": hex(&psio::to_pssz(&signed)),
        "blockMessage": hex(&Message::Block(BlockMessage { block: psio::pssz::Nested::new(&signed).unwrap() }).encode()),
        "frame": hex(&parts(&row).encode()),
        "frameWithoutProofs": hex(&parts(&psibase::stored_without_proofs(&row).unwrap()).encode()),
        "framePlain": hex(&parts(&plain).encode()),
        "inflated": said,
        "refused": [
            { "why": "its parts say they are longer than a block may be", "limit": 16 * 1024 * 1024, "frame": hex(&parts(&bomb).encode()) },
            { "why": "its parts say they are longer than a block may be", "limit": said - 1, "frame": hex(&parts(&row).encode()) },
            { "why": "a part does not decompress to the length it says", "limit": 16 * 1024 * 1024, "frame": hex(&parts(&one_more).encode()) },
            { "why": "it ends in a part", "limit": 16 * 1024 * 1024, "frame": hex(&parts(&cut).encode()) },
            { "why": "it has bytes after its last part", "limit": 16 * 1024 * 1024, "frame": hex(&parts(&longer).encode()) },
        ],
    });
    // A block with its section of failed events (header-v2.md, section
    // 10): the block of three transactions, with a record of 12 index
    // requests of which 2, 6 and 10 failed.
    let failed_events = {
        let (name, parts) = cases().into_iter().nth(2).unwrap();
        let mut signed = block_of(name, &parts);
        let without = signed.block.header.clone();
        let record = vec![0u8, 12, 0, 0b11, 0b0100_0100, 0b0100];
        let (mut leaves, proof) = preimages(&parts);
        leaves.push(record_leaf(&record));
        let with_record = root(&signed.block.header.previous, &leaves);
        signed.block.failedEvents = Some(record.clone());
        signed.block.header.trxHash = both(&with_record, &sha256(&proof)).into();
        let stripped = SignedBlock {
            block: signed.block.clone().without_proofs(),
            ..signed.clone()
        };
        let row = psibase::to_stored_with(&signed.block, None);
        // The fourth part's kind byte: before `le32(n)` and the record
        let kind = row.len() - record.len() - 5;
        assert_eq!(row[kind], psibase::PART_PLAIN);
        let (mut absent, mut deflated, mut longer) = (row.clone(), row.clone(), row.clone());
        absent[kind] = psibase::PART_ABSENT;
        deflated[kind] = psibase::PART_DEFLATE;
        longer.push(0);
        let parts_message = |row: &[u8]| {
            Message::BlockParts(psinode_net::BlockPartsMessage {
                block: row.to_vec(),
                signature: signed.signature.clone(),
                auxConsensusData: None,
            })
        };
        json!({
            "of": name,
            "failedEvents": hex(&record),
            "leaves": leaves.iter().map(|leaf| hex(leaf)).collect::<Vec<_>>(),
            "executionRoot": hex(&with_record),
            "trxHash": hex(&signed.block.header.trxHash[..]),
            "header": hex(&psio::to_pssz(&signed.block.header)),
            "blockId": hex(&block_id(&signed.block.header)[..]),
            "blockIdWithoutTheSection": hex(&block_id(&without)[..]),
            "block": hex(&psio::to_pssz(&signed.block)),
            "blockWithoutProofs": hex(&psio::to_pssz(&stripped.block)),
            "signedBlock": hex(&psio::to_pssz(&signed)),
            "signedBlockWithoutProofs": hex(&psio::to_pssz(&stripped)),
            "storedPlain": hex(&row),
            "storedPlainWithoutProofs": hex(&psibase::to_stored_with(&stripped.block, None)),
            "frame": hex(&parts_message(&row).encode()),
            "frameWithoutProofs": hex(&parts_message(&psibase::stored_without_proofs(&row).unwrap()).encode()),
            "notStored": [
                { "why": "the fourth part is 00", "row": hex(&absent) },
                { "why": "the fourth part is 02", "row": hex(&deflated) },
                { "why": "a byte after the fourth part", "row": hex(&longer) },
            ],
        })
    };
    json!({
        "failedEvents": failed_events,
        "blocks": blocks,
        "init": init,
        "initBefore": ["010400000000", "01050100000001", "01050100000000"],
        "stored": stored,
        "notStored": not_stored,
        "blockParts": block_parts,
    })
}

#[test]
fn blocks_and_their_hashes_are_as_the_vectors_say() {
    if std::env::var_os("PSIBASE_WRITE_BLOCK_SECTIONS_VECTORS").is_some() {
        let mut text = serde_json::to_string_pretty(&made()).unwrap();
        text.push('\n');
        std::fs::write(path(), text).unwrap();
    }
    let file: Value = serde_json::from_str(&std::fs::read_to_string(path()).unwrap()).unwrap();
    let text = |v: &Value| v.as_str().unwrap().to_string();
    let bytes = |v: &Value| unhex(v.as_str().unwrap());
    let list_of = |v: &Value| v.as_array().unwrap().iter().map(&bytes).collect::<Vec<_>>();

    let blocks = file["blocks"].as_array().unwrap();
    // 0, 1 and several transactions.
    let counts: Vec<usize> = blocks
        .iter()
        .map(|b| b["transactions"].as_array().unwrap().len())
        .collect();
    assert_eq!(counts, [0, 1, 3, 2]);

    for case in blocks {
        let name = text(&case["name"]);
        let parts: Parts = case["transactions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                (
                    bytes(&t["transaction"]),
                    list_of(&t["subjectiveData"]),
                    list_of(&t["proofs"]),
                )
            })
            .collect();

        // The leaves, the root and the two hashes, by the definition.
        let (leaves, proof) = preimages(&parts);
        let previous: [u8; 32] = bytes(&case["previous"]).try_into().unwrap();
        let root_by_definition = root(&previous, &leaves);
        assert_eq!(
            leaves.iter().map(|leaf| leaf.to_vec()).collect::<Vec<_>>(),
            list_of(&case["leaves"]),
            "{name}"
        );
        assert_eq!(hex(&proof), text(&case["proofPreimage"]), "{name}");
        assert_eq!(
            hex(&root_by_definition),
            text(&case["executionRoot"]),
            "{name}"
        );
        assert_eq!(hex(&sha256(&proof)[..]), text(&case["proofHash"]), "{name}");
        let trx_hash_by_definition = both(&root_by_definition, &sha256(&proof));
        assert_eq!(
            hex(&trx_hash_by_definition),
            text(&case["trxHash"]),
            "{name}"
        );
        // The root is no bytes, a leaf or a node.
        assert_eq!(
            root_by_definition.len(),
            match parts.len() {
                0 => 0,
                1 => 32,
                _ => 16,
            },
            "{name}"
        );
        if parts.is_empty() {
            // No leaf: no root, and the proof hash is of nothing.
            let nothing = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
            assert_eq!(text(&case["executionRoot"]), "");
            assert_eq!(text(&case["proofHash"]), nothing);
            assert_eq!(trx_hash_by_definition, sha256(&sha256(b"")[..]));
        }

        // The header and the id from the members.
        let header = BlockHeader {
            previous: bytes(&case["previous"]).try_into().unwrap(),
            blockNum: case["blockNum"].as_u64().unwrap() as u32,
            time: BlockTime::from_ticks(text(&case["time"]).parse().unwrap()),
            producer: account(&text(&case["producer"])),
            term: case["term"].as_u64().unwrap() as u32,
            commitNum: case["commitNum"].as_u64().unwrap() as u32,
            consensusState: bytes(&case["consensusState"]).try_into().unwrap(),
            trxHash: trx_hash_by_definition.into(),
            eventMerkleRoot: [0; 32].into(),
            newConsensus: None,
            authCode: None,
            previousDelta: None,
            deltaSet: None,
            deploymentRoot: None,
        };
        assert_eq!(
            hex(&psio::to_pssz(&header)),
            text(&case["header"]),
            "{name}"
        );
        let id = block_id(&header);
        assert_eq!(hex(&id[..]), text(&case["blockId"]), "{name}");
        // What the producer signs is the id, and the id is of the header:
        // nothing of the body is in either but through `trxHash`.
        assert_eq!(
            hex(&signed_bytes(&id)),
            text(&case["signedBytes"]),
            "{name}"
        );
        assert_eq!(
            psibase::BlockSignatureInfo::new(&id).as_ref(),
            &signed_bytes(&id)[..],
            "{name}"
        );
        if name == FIRST {
            assert_eq!((header.blockNum, header.previous), (2, [0; 32].into()));
        }

        // The block in both forms: decoded, encoded back, and built.
        let full: SignedBlock = psio::from_pssz(&bytes(&case["signedBlock"])).unwrap();
        let stripped: SignedBlock =
            psio::from_pssz(&bytes(&case["signedBlockWithoutProofs"])).unwrap();
        assert_eq!(
            hex(&psio::to_pssz(&full)),
            text(&case["signedBlock"]),
            "{name}"
        );
        assert_eq!(
            hex(&psio::to_pssz(&stripped)),
            text(&case["signedBlockWithoutProofs"]),
            "{name}"
        );
        assert_eq!(
            hex(&psio::to_pssz(&full.block)),
            text(&case["block"]),
            "{name}"
        );
        assert_eq!(
            hex(&psio::to_pssz(&stripped.block)),
            text(&case["blockWithoutProofs"]),
            "{name}"
        );
        assert_eq!(full.block.header, header, "{name}");
        assert_eq!(full.signature, bytes(&case["signature"]), "{name}");
        assert_eq!(full.block.transactions.len(), parts.len());
        for (i, (transaction, subjective, proofs)) in parts.iter().enumerate() {
            assert_eq!(
                full.block.transactions[i].bytes(),
                &transaction[..],
                "{name}"
            );
            assert_eq!(&full.block.subjectiveData[i], subjective, "{name}");
            assert_eq!(&full.block.proofs.as_ref().unwrap()[i], proofs, "{name}");
            let listed = &case["transactions"][i];
            assert_eq!(hex(&sha256(transaction)[..]), text(&listed["id"]), "{name}");
            // Every transaction is one a node can execute the form of.
            let decoded: Transaction = psio::from_pssz(transaction).unwrap();
            assert_eq!(decoded.claims.len(), proofs.len(), "{name}");
        }
        // The block log's row, nothing compressed: these bytes exactly,
        // and the block again from them; the header from the row alone.
        for (member, block) in [
            ("storedPlain", &full.block),
            ("storedPlainWithoutProofs", &stripped.block),
        ] {
            let row = bytes(&case[member]);
            assert_eq!(psibase::to_stored_with(block, None), row, "{name}");
            assert_eq!(&psibase::from_stored(&row).unwrap(), block, "{name}");
            assert_eq!(psibase::stored_header(&row).unwrap(), header, "{name}");
            assert_eq!(row[0], 1);
            assert_eq!(&row[1..5], &le32(bytes(&case["header"]).len())[..]);
            assert_eq!(
                &row[5..5 + bytes(&case["header"]).len()],
                &bytes(&case["header"])[..]
            );
        }
        assert_eq!(
            *bytes(&case["storedPlainWithoutProofs"]).last().unwrap(),
            0,
            "{name}: no proofs part"
        );

        // Without the section it is the same block: only the section is
        // gone, the id is the same, and it is shorter.
        assert_eq!(stripped.block.proofs, None, "{name}");
        assert_eq!(
            stripped.block,
            full.block.clone().without_proofs(),
            "{name}"
        );
        assert_eq!(stripped.signature, full.signature, "{name}");
        assert_eq!(block_id(&stripped.block.header), id, "{name}");
        assert!(bytes(&case["signedBlockWithoutProofs"]).len() < bytes(&case["signedBlock"]).len());

        // The node's functions agree with the definition.
        assert_eq!(trx_hash(&full.block), Some(header.trxHash), "{name}");
        assert_eq!(trx_hash(&stripped.block), Some(header.trxHash), "{name}");
        assert_eq!(full.block.proofHash, sha256(&proof), "{name}");
        assert_eq!(stripped.block.proofHash, sha256(&proof), "{name}");
        assert_eq!(
            proof_hash(full.block.proofs.as_ref().unwrap()),
            sha256(&proof),
            "{name}"
        );
        let root_of = |block: &Block| {
            execution_root(block)
                .unwrap()
                .map_or(Vec::new(), |root| root.as_bytes().to_vec())
        };
        assert_eq!(root_of(&full.block), root_by_definition, "{name}");
        assert_eq!(root_of(&stripped.block), root_by_definition, "{name}");
        assert!(body_matches_header(&full.block), "{name}");
        assert!(body_matches_header(&stripped.block), "{name}");
        // Fed one transaction at a time, as a producer feeds them, and
        // taken apart into transactions, as a node executes them.
        let mut hashes = BlockHashes::new(header.previous);
        let mut taken = full.block.clone();
        let transactions: Vec<SignedTransaction> = taken.take_transactions().collect();
        assert_eq!(transactions.len(), parts.len());
        let mut rebuilt = Block {
            header: header.clone(),
            proofHash: sha256(&proof),
            proofs: Some(Vec::new()),
            failedEvents: None,
            deltaCommits: None,
            ..Default::default()
        };
        for trx in transactions {
            hashes.push(&trx);
            rebuilt.push(trx);
        }
        assert_eq!(hashes.trx_hash(), header.trxHash, "{name}");
        assert_eq!(hashes.proof_hash(), sha256(&proof), "{name}");
        assert_eq!(rebuilt, full.block, "{name}");

        // A change anywhere in what a hash covers is seen by that hash
        // and not by the other.
        if !parts.is_empty() {
            let mut changed = full.block.clone();
            let last = changed.transactions.pop().unwrap();
            let mut raw = last.into_bytes();
            *raw.last_mut().unwrap() ^= 1;
            changed
                .transactions
                .push(psio::pssz::Nested::unchecked(raw));
            assert_ne!(trx_hash(&changed), Some(header.trxHash), "{name}");
            assert!(!body_matches_header(&changed), "{name}");
            let mut changed = full.block.clone();
            changed.subjectiveData.last_mut().unwrap().push(Vec::new());
            assert_ne!(trx_hash(&changed), Some(header.trxHash), "{name}");
            // (the proofs section is checked against `proofHash`, and
            // `proofHash` by `trxHash`)
            let mut changed = full.block.clone();
            changed
                .proofs
                .as_mut()
                .unwrap()
                .last_mut()
                .unwrap()
                .push(vec![1]);
            assert_eq!(trx_hash(&changed), Some(header.trxHash), "{name}");
            assert!(!body_matches_header(&changed), "{name}");
            let mut changed = stripped.block.clone();
            changed.proofHash[31] ^= 1;
            assert_ne!(trx_hash(&changed), Some(header.trxHash), "{name}");
            assert!(!body_matches_header(&changed), "{name}");
            // Sections of different lengths are no block.
            let mut changed = full.block.clone();
            changed.subjectiveData.pop();
            assert!(changed.check_sections().is_err() && !body_matches_header(&changed));
        }
    }

    // The first message of a connection.
    let init = file["init"].as_array().unwrap();
    assert_eq!(init.len(), 4);
    for case in init {
        let message = Message::Init(InitMessage {
            version: case["version"].as_u64().unwrap() as u32,
            proofs: case["proofs"].as_bool().unwrap(),
            compressed: case["compressed"].as_bool().unwrap(),
        });
        assert_eq!(
            case["version"].as_u64(),
            Some(u64::from(psinode_net::PROTOCOL_VERSION))
        );
        assert_eq!(hex(&message.encode()), text(&case["frame"]));
        assert_eq!(message.to_log_string(), text(&case["log"]));
        assert_eq!(
            psinode_net::decode_native(&bytes(&case["frame"])),
            Ok(Some(message))
        );
    }
    // The message as it was before (version 0, without `proofs`) is not
    // one of this protocol: it does not decode.
    // Nor the one of version 1 (with `proofs`, without `compressed`).
    let before = list_of(&file["initBefore"]);
    assert_eq!(
        before,
        [
            vec![1, 4, 0, 0, 0, 0],
            vec![1, 5, 1, 0, 0, 0, 1],
            vec![1, 5, 1, 0, 0, 0, 0]
        ]
    );
    for frame in &before {
        assert!(psinode_net::decode_native(frame).is_err());
    }

    // A block in compressed parts: the same signed block as the block
    // message's, whatever form its parts are in.
    let parts = &file["blockParts"];
    let signed: SignedBlock = psio::from_pssz(&bytes(&parts["signedBlock"])).unwrap();
    let Ok(Some(Message::Block(as_it_is))) =
        psinode_net::decode_native(&bytes(&parts["blockMessage"]))
    else {
        panic!("a block message")
    };
    assert_eq!(as_it_is.block.bytes(), bytes(&parts["signedBlock"]));
    let limit = parts["inflated"].as_u64().unwrap() as usize;
    for (name, block) in [
        ("frame", signed.block.clone()),
        ("framePlain", signed.block.clone()),
        ("frameWithoutProofs", signed.block.clone().without_proofs()),
    ] {
        let frame = bytes(&parts[name]);
        assert_eq!(frame[0], 47, "{name}");
        let Ok(Some(Message::BlockParts(message))) = psinode_net::decode_native(&frame) else {
            panic!("{name}")
        };
        assert_eq!(
            Message::BlockParts(message.clone()).encode(),
            frame,
            "{name}"
        );
        assert_eq!(
            psibase::from_stored_within(&message.block, limit).unwrap(),
            block,
            "{name}"
        );
        assert_eq!(message.signature, signed.signature, "{name}");
        assert_eq!(message.auxConsensusData, signed.auxConsensusData, "{name}");
        // The same id, and the body is the header's (R7).
        assert_eq!(
            psibase::block_id(&psibase::stored_header(&message.block).unwrap()),
            psibase::block_id(&signed.block.header)
        );
    }
    assert!(bytes(&parts["frame"]).len() < bytes(&parts["blockMessage"]).len() / 2);
    let refused = parts["refused"].as_array().unwrap();
    assert_eq!(refused.len(), 5);
    for case in refused {
        let Ok(Some(Message::BlockParts(message))) =
            psinode_net::decode_native(&bytes(&case["frame"]))
        else {
            panic!("a frame")
        };
        let error =
            psibase::from_stored_within(&message.block, case["limit"].as_u64().unwrap() as usize)
                .expect_err(&text(&case["why"]));
        assert_eq!(error.0, text(&case["why"]));
    }

    // A stored block with deflated parts: any reader gets the block from
    // the row; the row's bytes are this writer's.
    let stored = &file["stored"];
    let block: Block = psio::from_pssz(&bytes(&stored["block"])).unwrap();
    assert_eq!(psibase::from_stored(&bytes(&stored["row"])).unwrap(), block);
    assert_eq!(
        psibase::from_stored(&bytes(&stored["rowPlain"])).unwrap(),
        block
    );
    assert_eq!(
        psibase::to_stored_with(&block, None),
        bytes(&stored["rowPlain"])
    );
    assert!(bytes(&stored["row"]).len() < bytes(&stored["rowPlain"]).len() / 2);
    let not_stored = file["notStored"].as_array().unwrap();
    assert_eq!(not_stored.len(), 5);
    for case in not_stored {
        let error = psibase::from_stored(&bytes(&case["row"])).expect_err(&text(&case["why"]));
        assert!(
            error
                .to_string()
                .starts_with("block log row is not a stored block: "),
            "{error}"
        );
    }

    // The section of failed events (header-v2.md, section 10), from the
    // file's bytes alone: it is a leaf after the last transaction's,
    // every form of the block carries it, with or without the proofs.
    let section = &file["failedEvents"];
    let record = bytes(&section["failedEvents"]);
    let of = file["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|block| block["name"] == section["of"])
        .unwrap();
    let mut leaves: Vec<[u8; 32]> = list_of(&of["leaves"])
        .into_iter()
        .map(|leaf| leaf.try_into().unwrap())
        .collect();
    leaves.push(record_leaf(&record));
    assert_eq!(
        leaves.iter().map(|leaf| leaf.to_vec()).collect::<Vec<_>>(),
        list_of(&section["leaves"])
    );
    let previous: [u8; 32] = bytes(&of["previous"]).try_into().unwrap();
    let with_record = root(&previous, &leaves);
    assert_eq!(with_record, bytes(&section["executionRoot"]));
    let proof_hash_of: [u8; 32] = bytes(&of["proofHash"]).try_into().unwrap();
    assert_eq!(
        both(&with_record, &proof_hash_of).to_vec(),
        bytes(&section["trxHash"])
    );
    let with: Block = psio::from_pssz(&bytes(&section["block"])).unwrap();
    let stripped: Block = psio::from_pssz(&bytes(&section["blockWithoutProofs"])).unwrap();
    assert_eq!(with.failedEvents.as_deref(), Some(&record[..]));
    assert_eq!(psio::to_pssz(&with), bytes(&section["block"]));
    assert_eq!(
        psio::to_pssz(&stripped),
        bytes(&section["blockWithoutProofs"])
    );
    assert_eq!(stripped, with.clone().without_proofs());
    assert_eq!(
        stripped.failedEvents, with.failedEvents,
        "the section travels without the proofs"
    );
    assert_eq!(psio::to_pssz(&with.header), bytes(&section["header"]));
    assert_eq!(with.header.trxHash.to_vec(), bytes(&section["trxHash"]));
    assert_eq!(
        execution_root(&with).unwrap().unwrap().as_bytes(),
        &bytes(&section["executionRoot"])[..]
    );
    assert!(body_matches_header(&with) && body_matches_header(&stripped));
    assert_eq!(block_id(&with.header).to_vec(), bytes(&section["blockId"]));
    // Without the section the block is the block of `blocks`: its
    // bytes, its header and its id
    let mut absent = with.clone();
    absent.failedEvents = None;
    assert!(
        !body_matches_header(&absent),
        "the header commits to the section"
    );
    absent.header.trxHash = bytes(&of["trxHash"]).try_into().unwrap();
    assert_eq!(psio::to_pssz(&absent), bytes(&of["block"]));
    assert_eq!(
        block_id(&absent.header).to_vec(),
        bytes(&section["blockIdWithoutTheSection"])
    );
    assert_eq!(section["blockIdWithoutTheSection"], of["blockId"]);
    assert_ne!(section["blockId"], of["blockId"]);
    // A record that is changed, or put on a block that has none, is not
    // the header's
    let mut changed = with.clone();
    changed.failedEvents.as_mut().unwrap()[4] ^= 1;
    assert!(!body_matches_header(&changed));
    let mut added: Block = psio::from_pssz(&bytes(&of["block"])).unwrap();
    assert!(body_matches_header(&added));
    added.failedEvents = Some(record.clone());
    assert!(!body_matches_header(&added));
    // The signed block, and the stored form: a fourth part, as it is
    let signed: SignedBlock = psio::from_pssz(&bytes(&section["signedBlock"])).unwrap();
    assert_eq!(signed.block, with);
    assert_eq!(
        psio::from_pssz::<SignedBlock>(&bytes(&section["signedBlockWithoutProofs"]))
            .unwrap()
            .block,
        stripped
    );
    let row = bytes(&section["storedPlain"]);
    let mut by_hand = bytes(&of["storedPlain"]);
    by_hand.splice(5..5 + bytes(&of["header"]).len(), bytes(&section["header"]));
    by_hand.push(1);
    by_hand.extend_from_slice(&le32(record.len()));
    by_hand.extend_from_slice(&record);
    assert_eq!(row, by_hand);
    assert_eq!(psibase::to_stored_with(&with, None), row);
    assert_eq!(psibase::from_stored(&row).unwrap(), with);
    assert_eq!(
        psibase::stored_parts(&row).unwrap()[3],
        (psibase::PART_PLAIN, record.len())
    );
    assert_eq!(
        psibase::stored_parts(&bytes(&of["storedPlain"])).unwrap()[3],
        (psibase::PART_ABSENT, 0)
    );
    assert_eq!(
        psibase::stored_without_proofs(&row).unwrap(),
        bytes(&section["storedPlainWithoutProofs"])
    );
    assert_eq!(
        psibase::from_stored(&bytes(&section["storedPlainWithoutProofs"])).unwrap(),
        stripped
    );
    // (the compressor leaves the fourth part as it is)
    if let Some(compressed) = psibase::compress_stored(&row).unwrap() {
        assert_eq!(psibase::from_stored(&compressed).unwrap(), with);
        assert!(compressed.ends_with(&by_hand[by_hand.len() - record.len() - 5..]));
    }
    for (name, block) in [("frame", &with), ("frameWithoutProofs", &stripped)] {
        let Ok(Some(Message::BlockParts(message))) =
            psinode_net::decode_native(&bytes(&section[name]))
        else {
            panic!("{name}")
        };
        assert_eq!(
            &psibase::from_stored_within(&message.block, 16 * 1024 * 1024).unwrap(),
            block,
            "{name}"
        );
    }
    let refused = section["notStored"].as_array().unwrap();
    assert_eq!(refused.len(), 3);
    for case in refused {
        let error = psibase::from_stored(&bytes(&case["row"])).expect_err(&text(&case["why"]));
        assert_eq!(
            error.0, "it has bytes after its last part",
            "{}",
            case["why"]
        );
        assert!(psibase::stored_parts(&bytes(&case["row"])).is_err());
    }

    // The file is what this test would write.
    assert_eq!(
        file,
        made(),
        "run with PSIBASE_WRITE_BLOCK_SECTIONS_VECTORS=1"
    );
}
