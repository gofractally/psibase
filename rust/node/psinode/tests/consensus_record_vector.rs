//! The consensus record file is the same bytes in both nodes: one file,
//! `doc/consensus/vectors/consensus-record.bin`, that this test and the C++
//! `libraries/net/test/test_vectors.cpp` both read with their own reader
//! and compare with what `consensus-record.json` beside it lists
//! (`doc/consensus/vectors/README.md`).
//!
//! The file is written here, by the store itself, from the fixed values
//! below: three updates, so that both slots hold a state and the reader has
//! to take the one with the higher sequence number. This test fails when
//! the file is not what the store writes today; run it with
//! `PSIBASE_WRITE_RECORD_VECTOR=1` to write the file and the list again.

use psibase::{AccountNumber, Checksum256};
use psinode::consensus_record::{
    self, ConsensusRecord, ConsensusRecordStore, FILE_NAME, FILE_SIZE, HEADER_SIZE, SLOT_COUNT,
    SLOT_HEADER, SLOT_SIZE,
};
use psinode_net::ProducerConfirm;
use serde_json::{json, Value};
use std::path::PathBuf;

fn vectors() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../doc/consensus/vectors")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap()
}

/// 32 bytes: `first`, `first + 1`, ...
fn id(first: u8) -> Checksum256 {
    Checksum256(std::array::from_fn(|i| first.wrapping_add(i as u8)))
}

/// A signature of `len` bytes: `first`, `first + 3`, ...
fn signature(first: u8, len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| first.wrapping_add((i * 3) as u8))
        .collect()
}

fn chain() -> Checksum256 {
    id(0xc0)
}

/// The records, in the order they are stored.
fn records() -> Vec<ConsensusRecord> {
    vec![
        // A BFT producer with a prepared block and its proof.
        ConsensusRecord {
            producer: account("alice"),
            term: 7,
            voted_for: account("bob"),
            best_confirm: (6, 41, id(0x10)),
            best_prepared: (7, 42, id(0x30)),
            prepares: vec![
                ProducerConfirm {
                    producer: account("alice"),
                    signature: signature(1, 64),
                },
                ProducerConfirm {
                    producer: account("bob"),
                    signature: signature(2, 64),
                },
            ],
            next_prepares: None,
        },
        // In a joint consensus: prepares of the next producers too, with a
        // signature of another size.
        ConsensusRecord {
            producer: account("bob"),
            term: 0x01020304,
            voted_for: AccountNumber::default(),
            best_confirm: (0, 0, [0; 32].into()),
            best_prepared: (9, 0x0a0b0c0d, id(0x50)),
            prepares: vec![],
            next_prepares: Some(vec![ProducerConfirm {
                producer: account("carol"),
                signature: signature(3, 71),
            }]),
        },
        // A CFT producer: a term and a vote; a list that is present and
        // empty.
        ConsensusRecord {
            producer: account("carol"),
            term: 3,
            voted_for: account("carol"),
            best_confirm: (0, 0, [0; 32].into()),
            best_prepared: (0, 0, [0; 32].into()),
            prepares: vec![],
            next_prepares: Some(vec![]),
        },
    ]
}

/// The file the store writes for the records.
fn written() -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE_NAME);
    let mut store = ConsensusRecordStore::open(&file).unwrap();
    store.for_chain(&chain());
    for record in records() {
        store.store(&record).unwrap();
    }
    drop(store);
    std::fs::read(&file).unwrap()
}

fn block(order: &(u32, u32, Checksum256)) -> Value {
    json!({"term": order.0, "blockNum": order.1, "id": hex(&order.2[..])})
}

fn confirms(list: &[ProducerConfirm]) -> Value {
    Value::Array(
        list.iter()
            .map(|c| json!({"producer": c.producer.to_string(), "signature": hex(&c.signature)}))
            .collect(),
    )
}

/// What the list beside the file says of a state the reader returned.
fn listed(file: &[u8], image: &consensus_record::Image) -> Value {
    let records: Vec<Value> = image
        .records
        .iter()
        .map(|r| {
            json!({
                "producer": r.producer.to_string(),
                "term": r.term,
                "votedFor": r.voted_for.to_string(),
                "bestConfirm": block(&r.best_confirm),
                "bestPrepared": block(&r.best_prepared),
                "prepares": confirms(&r.prepares),
                "nextPrepares": r.next_prepares.as_deref().map(confirms),
            })
        })
        .collect();
    let slot = image.slot.unwrap();
    let start = HEADER_SIZE + slot * SLOT_SIZE;
    let size = u32::from_le_bytes(file[start + 40..start + 44].try_into().unwrap()) as usize;
    json!({
        "file": "consensus-record.bin",
        "size": file.len(),
        "sha256": hex(&psibase::sha256(file)[..]),
        "headerSize": HEADER_SIZE,
        "slotSize": SLOT_SIZE,
        "slotCount": SLOT_COUNT,
        "slot": slot,
        "sequence": image.sequence,
        "payload": hex(&file[start + SLOT_HEADER..start + SLOT_HEADER + size]),
        "chain": hex(&image.chain[..]),
        "records": records,
    })
}

#[test]
fn the_record_file_is_the_shared_vector() {
    let file = written();
    assert_eq!(file.len(), FILE_SIZE);
    let image = consensus_record::read(&file).unwrap();
    assert_eq!(image.chain, chain());
    assert_eq!(image.records, records());
    assert_eq!(image.sequence, 3);
    let bin = vectors().join("consensus-record.bin");
    let list = vectors().join("consensus-record.json");
    if std::env::var_os("PSIBASE_WRITE_RECORD_VECTOR").is_some() {
        std::fs::write(&bin, &file).unwrap();
        let mut text = serde_json::to_string_pretty(&listed(&file, &image)).unwrap();
        text.push('\n');
        std::fs::write(&list, text).unwrap();
        println!("wrote {} and {}", bin.display(), list.display());
        return;
    }
    let stored = std::fs::read(&bin).unwrap();
    assert!(
        stored == file,
        "{} is not the file the store writes for the fixed records",
        bin.display()
    );
}

/// The stored file, read by the reader the node uses, holds what the list
/// says. (The C++ test does the same with its reader.)
#[test]
fn the_shared_record_file_reads_as_listed() {
    let stored = std::fs::read(vectors().join("consensus-record.bin")).unwrap();
    let expected: Value = serde_json::from_str(
        &std::fs::read_to_string(vectors().join("consensus-record.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(stored.len() as u64, expected["size"].as_u64().unwrap());
    assert_eq!(stored.len(), FILE_SIZE);
    assert_eq!(
        expected["headerSize"].as_u64().unwrap() as usize,
        HEADER_SIZE
    );
    assert_eq!(expected["slotSize"].as_u64().unwrap() as usize, SLOT_SIZE);
    assert_eq!(expected["slotCount"].as_u64().unwrap() as usize, SLOT_COUNT);
    assert_eq!(stored[..HEADER_SIZE], consensus_record::header()[..]);
    let image = consensus_record::read(&stored).unwrap();
    assert_eq!(listed(&stored, &image), expected);
    // The payload of the slot is what the encoder gives for the state.
    assert_eq!(
        hex(&consensus_record::encode(&image.chain, &image.records)),
        expected["payload"].as_str().unwrap()
    );
    // And through the store, on a copy (the store maps its file for
    // writing, and this one belongs to the source tree).
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join(FILE_NAME);
    std::fs::write(&copy, &stored).unwrap();
    let store = ConsensusRecordStore::peek(&copy).unwrap();
    assert_eq!(
        hex(&store.chain_id()[..]),
        expected["chain"].as_str().unwrap()
    );
    assert_eq!(store.records(), image.records.as_slice());
    assert_eq!(store.records(), records().as_slice());
    assert_eq!(*store.chain_id(), chain());
    drop(store);
    assert!(
        std::fs::read(&copy).unwrap() == stored,
        "a look at the file changed it"
    );
}
