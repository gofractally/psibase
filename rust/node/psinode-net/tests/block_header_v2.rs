//! `doc/consensus/vectors/block-header-v2.json`: the block header with
//! `trxHash` and `previousDelta`, the bytes its id is the hash of, and the
//! id, for each combination of its optional members
//! (`doc/consensus/header-v2.md`).
//!
//! The file is made here from fixed values:
//!
//! ```sh
//! PSIBASE_WRITE_BLOCK_HEADER_V2_VECTORS=1 cargo test --offline --locked -p psinode-net --test block_header_v2
//! ```
//!
//! Without the variable the test reads the file, requires it to be what
//! the fixed values give, and holds every case to the id rule from the
//! file's bytes alone.
#![allow(non_snake_case)]

use psibase::{
    block_id, sha256, AccountNumber, BlockHeader, BlockHeaderAuthAccount, BlockHeaderCode, BlockInfo, BlockTime,
    CftConsensus, Claim, Consensus, ConsensusData, Producer, StateDeltaRef,
};
use serde_json::{json, Value};

fn path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../doc/consensus/vectors/block-header-v2.json")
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

fn new_consensus() -> Consensus {
    Consensus {
        data: ConsensusData::CftConsensus(CftConsensus {
            producers: vec![Producer {
                name: account("prod"),
                auth: Claim {
                    service: account("verify-sig"),
                    rawData: vec![0xa1, 0xa2, 0xa3],
                },
                finality: None,
            }],
        }),
        services: vec![BlockHeaderAuthAccount {
            codeNum: account("verify-sig"),
            codeHash: sha256(b"psibase header v2 vector code"),
            vmType: 0,
            vmVersion: 0,
        }],
        wasmConfig: Default::default(),
        aggregateFinality: None,
    }
}

fn auth_code() -> Vec<BlockHeaderCode> {
    vec![BlockHeaderCode {
        vmType: 0,
        vmVersion: 0,
        code: b"psibase header v2 vector code".to_vec(),
    }]
}

fn previous_delta() -> StateDeltaRef {
    StateDeltaRef {
        id: sha256(b"psibase header v2 vector delta"),
        size: 0x0102_0304_0506,
    }
}

/// The cases: a name, and which of `newConsensus`, `authCode` and
/// `previousDelta` the header has. The first is a chain's first block
/// (block 2); the others are block 7 and differ in nothing but these
/// members.
const CASES: [(&str, bool, bool, bool); 7] = [
    ("neither", false, false, false),
    ("authCode", false, true, false),
    ("previousDelta", false, false, true),
    ("both", false, true, true),
    ("newConsensus", true, false, false),
    ("newConsensusAndPreviousDelta", true, false, true),
    ("all", true, true, true),
];

fn header_of(name: &str, consensus: bool, code: bool, delta: bool) -> BlockHeader {
    let first = name == "neither";
    BlockHeader {
        previous: if first {
            [0; 32]
        } else {
            let mut id = sha256(b"psibase header v2 vector");
            id[..4].copy_from_slice(&6u32.to_be_bytes());
            id
        },
        blockNum: if first { 2 } else { 7 },
        time: BlockTime::from_ticks(1_800_000_000_000_000),
        producer: account("prod"),
        term: if first { 0 } else { 3 },
        commitNum: if first { 0 } else { 5 },
        consensusState: sha256(b"psibase header v2 vector consensus"),
        // (of a block without transactions: doc/consensus/block-sections.md, section 2)
        trxHash: {
            let empty = sha256(b"");
            sha256(&[empty, empty].concat())
        },
        eventMerkleRoot: [0; 32],
        newConsensus: consensus.then(new_consensus),
        authCode: code.then(auth_code),
        previousDelta: delta.then(previous_delta),
        deltaSet: None,
    }
}

fn made() -> Value {
    let cases: Vec<Value> = CASES
        .iter()
        .map(|&(name, consensus, code, delta)| {
            let header = header_of(name, consensus, code, delta);
            let mut without_code = header.clone();
            without_code.authCode = None;
            let hashed = psio::to_pssz(&without_code);
            let mut id = sha256(&hashed);
            id[..4].copy_from_slice(&header.blockNum.to_be_bytes());
            json!({
                "name": name,
                "blockNum": header.blockNum,
                "hasNewConsensus": consensus,
                "hasAuthCode": code,
                "hasPreviousDelta": delta,
                "members": {
                    "previous": hex(&header.previous),
                    "blockNum": header.blockNum,
                    "timeMicroseconds": header.time.ticks(),
                    "producer": header.producer.to_string(),
                    "term": header.term,
                    "commitNum": header.commitNum,
                    "consensusState": hex(&header.consensusState),
                    "trxHash": hex(&header.trxHash),
                    "eventMerkleRoot": hex(&header.eventMerkleRoot),
                    "newConsensus": header.newConsensus.as_ref().map(|c| hex(&psio::to_pssz(c))),
                    "authCode": header.authCode.as_ref().map(|codes| codes
                        .iter()
                        .map(|c| json!({"vmType": c.vmType, "vmVersion": c.vmVersion, "code": hex(&c.code)}))
                        .collect::<Vec<_>>()),
                    "previousDelta": header.previousDelta.map(|d| json!({"id": hex(&d.id), "size": d.size})),
                },
                "header": hex(&psio::to_pssz(&header)),
                "hashed": hex(&hashed),
                "id": hex(&id),
            })
        })
        .collect();
    json!({
        "comment": "doc/consensus/header-v2.md. header: the PSSZ of the BlockHeader. hashed: the PSSZ of the same header with authCode absent and every other member kept (previousDelta too). id: SHA-256(hashed) with blockNum, most significant byte first, over its first four bytes. members.newConsensus is the PSSZ of the Consensus (one CFT producer `prod` with the claim verify-sig a1a2a3, one service verify-sig, the default wasmConfig, no aggregateFinality). Made by rust/node/psinode-net/tests/block_header_v2.rs.",
        "cases": cases,
    })
}

#[test]
fn headers_and_their_ids_are_as_the_vectors_say() {
    if std::env::var_os("PSIBASE_WRITE_BLOCK_HEADER_V2_VECTORS").is_some() {
        let mut text = serde_json::to_string_pretty(&made()).unwrap();
        text.push('\n');
        std::fs::write(path(), text).unwrap();
    }
    let file: Value = serde_json::from_str(&std::fs::read_to_string(path()).unwrap()).unwrap();
    assert_eq!(file, made(), "run with PSIBASE_WRITE_BLOCK_HEADER_V2_VECTORS=1");

    let cases = file["cases"].as_array().unwrap();
    assert_eq!(cases.len(), CASES.len());
    let field = |case: &Value, name: &str| unhex(case[name].as_str().unwrap());
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let header_bytes = field(case, "header");
        let hashed = field(case, "hashed");
        let id = field(case, "id");

        // The id rule, from the file's bytes alone.
        let block_num = case["blockNum"].as_u64().unwrap() as u32;
        let mut expected = sha256(&hashed);
        expected[..4].copy_from_slice(&block_num.to_be_bytes());
        assert_eq!(id, expected, "{name}");

        // The header reads back, and packs to the same bytes.
        let header: BlockHeader = psio::from_pssz(&header_bytes).unwrap();
        assert_eq!(psio::to_pssz(&header), header_bytes, "{name}");
        assert_eq!(header.blockNum, block_num, "{name}");
        assert_eq!(header.newConsensus.is_some(), case["hasNewConsensus"].as_bool().unwrap(), "{name}");
        assert_eq!(header.authCode.is_some(), case["hasAuthCode"].as_bool().unwrap(), "{name}");
        assert_eq!(header.previousDelta.is_some(), case["hasPreviousDelta"].as_bool().unwrap(), "{name}");

        // What is hashed is the header without authCode and nothing else
        // changed: previousDelta stays.
        let read: BlockHeader = psio::from_pssz(&hashed).unwrap();
        assert!(read.authCode.is_none(), "{name}");
        let mut without_code = header.clone();
        without_code.authCode = None;
        assert_eq!(read, without_code, "{name}");
        assert_eq!(read.previousDelta, header.previousDelta, "{name}");
        if header.authCode.is_none() {
            assert_eq!(hashed, header_bytes, "{name}");
        } else {
            assert_ne!(hashed, header_bytes, "{name}");
        }

        // The node's functions.
        assert_eq!(block_id(&header).to_vec(), id, "{name}");
        assert_eq!(BlockInfo::new(header.clone()).blockId.to_vec(), id, "{name}");
        assert_eq!(block_id(&without_code).to_vec(), id, "{name}");
    }

    let by_name = |name: &str| cases.iter().find(|c| c["name"] == name).unwrap();
    // authCode is not in the id; previousDelta and newConsensus are.
    assert_eq!(by_name("both")["id"], by_name("previousDelta")["id"]);
    assert_eq!(by_name("both")["hashed"], by_name("previousDelta")["header"]);
    assert_eq!(by_name("all")["id"], by_name("newConsensusAndPreviousDelta")["id"]);
    assert_ne!(by_name("authCode")["id"], by_name("both")["id"]);
    assert_ne!(by_name("previousDelta")["id"], by_name("newConsensusAndPreviousDelta")["id"]);
    assert_ne!(by_name("newConsensus")["id"], by_name("newConsensusAndPreviousDelta")["id"]);

    // A header with neither trailing optional has the bytes of a header
    // from before previousDelta existed: nothing of the members is there.
    let neither = field(by_name("neither"), "header");
    let fixed = u32::from_le_bytes(neither[..4].try_into().unwrap()) as usize;
    assert_eq!(neither.len(), 4 + fixed);
    // previous 32, blockNum 4, time 8, producer 8, term 4, commitNum 4,
    // consensusState 32, trxHash 32, eventMerkleRoot 32
    assert_eq!(fixed, 156);
    // trxHash is where trxMerkleRoot was: 32 bytes from byte 96 of the
    // fixed part.
    assert_eq!(neither[4 + 92..4 + 124], unhex(by_name("neither")["members"]["trxHash"].as_str().unwrap())[..]);
    // previousDelta present: three offsets more in the fixed part, and the
    // 40 bytes of the reference (id, then size least significant first)
    // are the header's last.
    let delta = field(by_name("previousDelta"), "header");
    let fixed = u32::from_le_bytes(delta[..4].try_into().unwrap()) as usize;
    assert_eq!(fixed, 156 + 12);
    let reference = previous_delta();
    let mut tail = reference.id.to_vec();
    tail.extend_from_slice(&reference.size.to_le_bytes());
    assert_eq!(delta[delta.len() - 40..], tail[..]);
    let both = field(by_name("both"), "header");
    assert_eq!(both[both.len() - 40..], tail[..]);
}
