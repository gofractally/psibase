//! The proof that a transaction is in a block (gofractally/psibase#3278;
//! packages/system/Transact/PUSH-LEVELS.md, "The proof"): the record a
//! node hands the sender of a transaction, the check of it, the reply to
//! a push that carries it, and what the command-line client does with it.
//!
//! What is expected of the record is not made here. It is
//! `doc/consensus/vectors/inclusion-proof.json`, which its maker writes
//! with every value of every step (`tests/inclusion_proof_vectors.rs`):
//! this file is its Rust reader. Where a test makes a block of its own,
//! the tree over it is the library's, which `tests/transaction_tree.rs`
//! holds to the rule.
#![allow(non_snake_case)]

use psibase::{
    block_id, check_inclusion_proof, check_packed_inclusion_proof, check_push_reply_proof,
    exact_pssz, fold_transaction_tree_path, get_block_num, inclusion_proof_block,
    packed_header_block_id, packed_inclusion_proof_block, packed_transaction_id,
    sent_transaction_id, sha256, split_transaction_tree_path, subjective_data_hash,
    transaction_leaf, transaction_tree_leaves, transaction_tree_path,
    transaction_tree_path_lengths, tree_node, trx_hash, trx_hash_of, AccountNumber, Action, Block,
    BlockHeader, BlockHeaderCode, Checksum256, InclusionProof, MethodNumber, PushBlock,
    PushRefusal, PushRefusalError, PushReply, SignedTransaction, Transaction, TransactionTrace,
    TreeHash,
};
use serde_json::Value;

// ---------------------------------------------------------------------
// The vector files

fn vectors(name: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../doc/consensus/vectors")
        .join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path:?}: {e}"))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn upper(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// The bytes of the file's hex: two lower-case digits a byte.
fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "an odd number of hex digits");
    assert!(
        text.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)),
        "the file's hex is lower case"
    );
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn bytes_of(value: &Value, member: &str) -> Vec<u8> {
    unhex(value[member].as_str().unwrap_or_else(|| panic!("{member}")))
}

fn hash_of(value: &Value, member: &str) -> Checksum256 {
    bytes_of(value, member)
        .try_into()
        .unwrap_or_else(|_| panic!("{member} is 32 bytes"))
}

fn number_of(value: &Value, member: &str) -> u32 {
    let number = value[member].as_u64().unwrap_or_else(|| panic!("{member}"));
    u32::try_from(number).unwrap()
}

/// One step of a fold as the file has it: the node over what the reader
/// has (on `left`, or on the right) and `other`.
struct Step {
    level: u32,
    index: u32,
    left: bool,
    other: Vec<u8>,
    value: Vec<u8>,
}

/// A record that proves its block, with what a reader finds on the way.
struct Proves {
    name: String,
    transaction_id: Checksum256,
    block_id: Checksum256,
    packed: Vec<u8>,
    /// The record, from the members the file gives one by one.
    proof: InclusionProof,
    header_previous: Checksum256,
    header_block_num: u32,
    header_trx_hash: Checksum256,
    subjective_list: Vec<u8>,
    subjective_hash: Checksum256,
    leaf: Checksum256,
    steps: Vec<Step>,
    root: Vec<u8>,
    trx_preimage: Vec<u8>,
}

fn proves() -> Vec<Proves> {
    vectors("inclusion-proof.json")["proves"]
        .as_array()
        .unwrap()
        .iter()
        .map(|case| Proves {
            name: case["name"].as_str().unwrap().to_string(),
            transaction_id: hash_of(case, "transactionId"),
            block_id: hash_of(case, "blockId"),
            packed: bytes_of(case, "packed"),
            proof: InclusionProof {
                place: number_of(case, "place"),
                leaves: number_of(case, "leaves"),
                subjective: case["subjective"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|item| unhex(item.as_str().unwrap()))
                    .collect(),
                siblings: bytes_of(case, "siblings"),
                proofHash: hash_of(case, "proofHash"),
                header: bytes_of(case, "header"),
            },
            header_previous: hash_of(case, "headerPrevious"),
            header_block_num: number_of(case, "headerBlockNum"),
            header_trx_hash: hash_of(case, "headerTrxHash"),
            subjective_list: bytes_of(case, "subjectiveList"),
            subjective_hash: hash_of(case, "subjectiveHash"),
            leaf: hash_of(case, "leaf"),
            steps: case["steps"]
                .as_array()
                .unwrap()
                .iter()
                .map(|step| Step {
                    level: number_of(step, "level"),
                    index: number_of(step, "index"),
                    left: match step["side"].as_str().unwrap() {
                        "left" => true,
                        "right" => false,
                        other => panic!("side {other}"),
                    },
                    other: bytes_of(step, "other"),
                    value: bytes_of(step, "value"),
                })
                .collect(),
            root: bytes_of(case, "root"),
            trx_preimage: bytes_of(case, "trxPreimage"),
        })
        .collect()
}

fn the_case(name: &str) -> Proves {
    proves()
        .into_iter()
        .find(|case| case.name == name)
        .unwrap_or_else(|| panic!("the file has no case \"{name}\""))
}

/// Bytes that must not prove the transaction to be in the block.
struct Refused {
    name: String,
    transaction_id: Checksum256,
    block_id: Checksum256,
    packed: Vec<u8>,
}

fn refused() -> Vec<Refused> {
    vectors("inclusion-proof.json")["refused"]
        .as_array()
        .unwrap()
        .iter()
        .map(|case| Refused {
            name: case["name"].as_str().unwrap().to_string(),
            transaction_id: hash_of(case, "transactionId"),
            block_id: hash_of(case, "blockId"),
            packed: bytes_of(case, "packed"),
        })
        .collect()
}

/// `list(v)`: the number of items in four bytes, then each item after its
/// length in four, low byte first.
fn list(items: &[Vec<u8>]) -> Vec<u8> {
    let mut out = (items.len() as u32).to_le_bytes().to_vec();
    for item in items {
        out.extend_from_slice(&(item.len() as u32).to_le_bytes());
        out.extend_from_slice(item);
    }
    out
}

// ---------------------------------------------------------------------
// The record and its check

/// THE RULE, on every case of the file: the record is the file's bytes,
/// each value a reader finds on the way is the file's, and both forms of
/// the check say the block the file says.
#[test]
fn every_record_of_the_vectors_proves_its_block_and_every_step_is_the_files() {
    let cases = proves();
    assert_eq!(cases.len(), 18);
    for case in &cases {
        let name = &case.name;
        let proof = &case.proof;
        let id = &case.transaction_id;

        // The record's packing is the file's bytes, and the bytes are
        // read as that record: no length leads it, and its fixed part is
        // 52 bytes, after which its first variable member begins.
        assert_eq!(hex(&psio::to_pssz(proof)), hex(&case.packed), "{name}");
        assert_eq!(
            exact_pssz::<InclusionProof>(&case.packed).ok().as_ref(),
            Some(proof),
            "{name}"
        );
        assert_eq!(&case.packed[8..12], &52u32.to_le_bytes()[..], "{name}");

        // The header: exactly packed, without authCode, and the three
        // members a reader takes from it.
        let header: BlockHeader = exact_pssz(&proof.header).unwrap_or_else(|_| panic!("{name}"));
        assert_eq!(psio::to_pssz(&header), proof.header, "{name}");
        assert!(header.authCode.is_none(), "{name}");
        assert_eq!(header.previous, case.header_previous, "{name}");
        assert_eq!(header.blockNum, case.header_block_num, "{name}");
        assert_eq!(header.trxHash, case.header_trx_hash, "{name}");

        // The leaf
        assert_eq!(list(&proof.subjective), case.subjective_list, "{name}");
        assert_eq!(
            sha256(&case.subjective_list),
            case.subjective_hash,
            "{name}"
        );
        assert_eq!(
            subjective_data_hash(&proof.subjective),
            case.subjective_hash,
            "{name}"
        );
        assert_eq!(
            transaction_leaf(id, &case.subjective_hash),
            case.leaf,
            "{name}"
        );

        // The path, cut: each hash is a step's other side, as long.
        let path = split_transaction_tree_path(proof.place, proof.leaves, &proof.siblings)
            .unwrap_or_else(|| panic!("{name}: the path is not cut"));
        assert_eq!(
            path.iter()
                .map(|hash| hex(hash.as_bytes()))
                .collect::<Vec<_>>(),
            case.steps
                .iter()
                .map(|step| hex(&step.other))
                .collect::<Vec<_>>(),
            "{name}"
        );
        assert_eq!(
            transaction_tree_path_lengths(proof.place, proof.leaves),
            Some(case.steps.iter().map(|step| step.other.len()).collect()),
            "{name}"
        );

        // The fold, a step at a time: the node over what the reader has
        // and the other side, at the level and index the file says.
        let mut has = TreeHash::Leaf(case.leaf);
        for (step, other) in case.steps.iter().zip(&path) {
            let node = if step.left {
                tree_node(&header.previous, step.level, step.index, &has, other)
            } else {
                tree_node(&header.previous, step.level, step.index, other, &has)
            };
            assert_eq!(hex(&node), hex(&step.value), "{name}: level {}", step.level);
            has = TreeHash::Node(node);
        }
        assert_eq!(hex(has.as_bytes()), hex(&case.root), "{name}");
        // And the library's fold comes to the same root.
        let root = fold_transaction_tree_path(
            &case.leaf,
            proof.place,
            proof.leaves,
            &path,
            &header.previous,
        )
        .unwrap_or_else(|| panic!("{name}: the path does not fold"));
        assert_eq!(hex(root.as_bytes()), hex(&case.root), "{name}");
        assert_eq!(
            case.root.len(),
            if proof.leaves == 1 { 32 } else { 16 },
            "{name}"
        );

        // trxHash
        assert_eq!(
            hex(&[root.as_bytes(), &proof.proofHash[..]].concat()),
            hex(&case.trx_preimage),
            "{name}"
        );
        assert_eq!(sha256(&case.trx_preimage), header.trxHash, "{name}");
        assert_eq!(
            trx_hash_of(Some(&root), &proof.proofHash),
            header.trxHash,
            "{name}"
        );

        // The block's id: the hash of the header's bytes as they are
        // given, the block's number over its first four bytes.
        let mut hashed = sha256(&proof.header);
        hashed[..4].copy_from_slice(&header.blockNum.to_be_bytes());
        assert_eq!(hashed, case.block_id, "{name}");
        assert_eq!(
            packed_header_block_id(&proof.header).ok(),
            Some(case.block_id),
            "{name}"
        );
        assert_eq!(block_id(&header), case.block_id, "{name}");

        // THE CHECK, of the record and of its packed bytes.
        assert_eq!(
            inclusion_proof_block(id, proof),
            Some(case.block_id),
            "{name}"
        );
        assert_eq!(
            packed_inclusion_proof_block(id, &case.packed),
            Some(case.block_id),
            "{name}"
        );
        assert!(check_inclusion_proof(id, proof, &case.block_id), "{name}");
        assert!(
            check_packed_inclusion_proof(id, &case.packed, &case.block_id),
            "{name}"
        );
        // The caller names the block it expects: for any other, no.
        for byte in [0, 3, 4, 31] {
            let mut another = case.block_id;
            another[byte] ^= 1;
            assert!(!check_inclusion_proof(id, proof, &another), "{name}");
            assert!(
                !check_packed_inclusion_proof(id, &case.packed, &another),
                "{name}"
            );
        }
    }
}

/// The two records of the file's `refused` that are proofs, of another
/// block than the one the caller names. Every other shows no block.
const PROOFS_OF_ANOTHER_BLOCK: [&str; 2] =
    ["one bit of the header changed", "the id of another block"];

/// Every refused record of the file: the check of the packed bytes says
/// no. Those that are a record's packing at all are refused as a record
/// too; the others are bytes no record is packed to.
#[test]
fn every_refused_record_of_the_vectors_proves_nothing() {
    let cases = refused();
    assert_eq!(cases.len(), 20);
    let mut records = 0;
    let mut of_another_block = Vec::new();
    for case in &cases {
        let name = &case.name;
        let id = &case.transaction_id;
        assert!(
            !check_packed_inclusion_proof(id, &case.packed, &case.block_id),
            "{name}"
        );
        let shown = packed_inclusion_proof_block(id, &case.packed);
        assert_ne!(shown, Some(case.block_id), "{name}");
        if shown.is_some() {
            of_another_block.push(name.as_str());
        }
        if let Ok(record) = exact_pssz::<InclusionProof>(&case.packed) {
            records += 1;
            assert!(
                !check_inclusion_proof(id, &record, &case.block_id),
                "{name}"
            );
            assert_eq!(inclusion_proof_block(id, &record), shown, "{name}");
        }
    }
    // (the first ten, a byte after the record, one byte short, which is
    // a record with a shorter header, and the last, whose header holds a
    // claim in a longer form)
    assert_eq!(records, 13);
    assert_eq!(of_another_block, PROOFS_OF_ANOTHER_BLOCK);
}

/// A PROOF'S HEADER IS HELD TO EXACTNESS INSIDE ITS CONSENSUS RECORD TOO
/// (doc/consensus/header-v2.md, L3). The last refused case of the file is
/// the proof of the case with new producers, with one claim of the
/// header's record in the longer form that a transaction's reader takes.
/// The record is exactly a record. The format's plain reader READS the
/// header in it, as the header of that case. Every hash holds for it, up
/// to the id the file gives, which is the id of the header's bytes as they
/// are. It is refused because those bytes are not the packing of the
/// header they hold, and for nothing else.
#[test]
fn a_proof_whose_header_holds_a_claim_in_a_longer_form_is_refused() {
    let cases = refused();
    let case = cases.last().unwrap();
    assert!(
        case.name.contains("one claim has a fixed part of 40"),
        "the last refused case is {}",
        case.name
    );
    let of = the_case("header with new producers, one with a finality key");
    let id = &case.transaction_id;
    assert_eq!(id, &of.transaction_id);
    // Exactly a record, and that case's record but for its header
    let record = exact_pssz::<InclusionProof>(&case.packed)
        .unwrap_or_else(|_| panic!("the bytes are not a record's packing"));
    let mut with_the_plain_header = record.clone();
    with_the_plain_header.header = of.proof.header.clone();
    assert_eq!(with_the_plain_header, of.proof);
    // The header in it is four bytes longer; the plain reader reads it as
    // that case's header, so it is not the packing of the header it holds
    let header: BlockHeader =
        psio::from_pssz(&record.header).expect("the format's reader reads the header");
    assert_eq!(psio::to_pssz(&header), of.proof.header);
    assert_eq!(record.header.len(), of.proof.header.len() + 4);
    // Every hash holds: the leaf folds to the header's trxHash, and the id
    // the file gives is the id of the header's bytes as they are given
    let path = split_transaction_tree_path(record.place, record.leaves, &record.siblings)
        .expect("the path is whole");
    let leaf = transaction_leaf(id, &subjective_data_hash(&record.subjective));
    let root =
        fold_transaction_tree_path(&leaf, record.place, record.leaves, &path, &header.previous)
            .expect("the path folds");
    assert_eq!(trx_hash_of(Some(&root), &record.proofHash), header.trxHash);
    let mut of_the_bytes = sha256(&record.header);
    of_the_bytes[..4].copy_from_slice(&header.blockNum.to_be_bytes());
    assert_eq!(of_the_bytes, case.block_id);
    assert_ne!(case.block_id, of.block_id);
    // And it shows no block at all: not the one given, not that case's
    assert!(packed_header_block_id(&record.header).is_err());
    assert_eq!(inclusion_proof_block(id, &record), None);
    assert_eq!(packed_inclusion_proof_block(id, &case.packed), None);
    for block in [&case.block_id, &of.block_id] {
        assert!(!check_inclusion_proof(id, &record, block));
        assert!(!check_packed_inclusion_proof(id, &case.packed, block));
    }
}

/// THE RULE of the form that takes the bytes, on every byte string of
/// the file and on each of them with one bit of one byte changed, one
/// byte left out and one byte put in: the bytes are taken exactly when
/// they are the packing of the record that is read from them (read,
/// pack, compare), and what is then said of them is what is said of that
/// record.
#[test]
fn the_packed_form_takes_bytes_only_when_they_are_the_packing_of_the_record_they_hold() {
    let strings: Vec<(Checksum256, Vec<u8>)> = proves()
        .into_iter()
        .map(|case| (case.transaction_id, case.packed))
        .chain(
            refused()
                .into_iter()
                .map(|case| (case.transaction_id, case.packed)),
        )
        .collect();
    assert_eq!(strings.len(), 18 + 20);
    let (mut tried, mut packings, mut proofs, mut read_and_not_a_packing) = (0, 0, 0, 0);
    for (id, packed) in &strings {
        let mut neighbours = vec![packed.clone()];
        for at in 0..packed.len() {
            for bit in [0x01, 0x80] {
                let mut changed = packed.clone();
                changed[at] ^= bit;
                neighbours.push(changed);
            }
            let mut shorter = packed.clone();
            shorter.remove(at);
            neighbours.push(shorter);
        }
        for at in 0..=packed.len() {
            let mut longer = packed.clone();
            longer.insert(at, 0);
            neighbours.push(longer);
        }
        for bytes in &neighbours {
            let read = psio::from_pssz::<InclusionProof>(bytes).ok();
            let record = read
                .as_ref()
                .filter(|record| psio::to_pssz(*record) == *bytes);
            let by_the_rule = record.and_then(|record| inclusion_proof_block(id, record));
            assert_eq!(
                packed_inclusion_proof_block(id, bytes),
                by_the_rule,
                "{}",
                hex(bytes)
            );
            tried += 1;
            packings += usize::from(record.is_some());
            proofs += usize::from(by_the_rule.is_some());
            read_and_not_a_packing += usize::from(read.is_some() && record.is_none());
        }
    }
    // (What psio's reader takes of these byte strings that is not a
    // packing is not held here: the form that takes the bytes does not
    // lean on it. The number is printed for whoever asks.)
    println!(
        "{tried} byte strings: {packings} are a record's packing, {proofs} of them a proof \
         of some block; {read_and_not_a_packing} are read by psio's reader and are no packing"
    );
    assert!(tried > 40_000, "{tried}");
    assert!(packings > 10_000, "{packings}");
    // (the 18 of the file, the two of `refused` that are proofs of
    // another block, and their neighbours that are a header of another
    // block)
    assert!(proofs > 20, "{proofs}");
}

/// One bit of each byte of each member, on the longest path: nothing is
/// left that is not held.
#[test]
fn a_record_changed_in_any_byte_proves_nothing() {
    let case = the_case("the first of nine (the longest path)");
    let (id, proof, block) = (&case.transaction_id, &case.proof, &case.block_id);
    assert!(check_inclusion_proof(id, proof, block));
    let refused = |changed: &InclusionProof, what: &str| {
        assert!(!check_inclusion_proof(id, changed, block), "{what}");
        assert!(
            !check_packed_inclusion_proof(id, &psio::to_pssz(changed), block),
            "{what}, packed"
        );
    };

    for i in 0..proof.siblings.len() {
        let mut changed = proof.clone();
        changed.siblings[i] ^= 0x10;
        refused(&changed, &format!("byte {i} of the path"));
    }
    for i in 0..proof.header.len() {
        let mut changed = proof.clone();
        changed.header[i] ^= 0x10;
        refused(&changed, &format!("byte {i} of the header"));
    }
    for i in 0..32 {
        let mut changed = proof.clone();
        changed.proofHash[i] ^= 0x10;
        refused(&changed, &format!("byte {i} of proofHash"));
        let mut another = *id;
        another[i] ^= 0x10;
        assert!(
            !check_inclusion_proof(&another, proof, block),
            "byte {i} of the id"
        );
        assert!(
            !check_packed_inclusion_proof(&another, &case.packed, block),
            "byte {i} of the id, packed"
        );
    }
    assert!(!proof.subjective.is_empty());
    for item in 0..proof.subjective.len() {
        for i in 0..proof.subjective[item].len() {
            let mut changed = proof.clone();
            changed.subjective[item][i] ^= 0x10;
            refused(
                &changed,
                &format!("byte {i} of item {item} of the subjective data"),
            );
        }
    }
    // An item more, an item fewer
    let mut changed = proof.clone();
    changed.subjective.push(Vec::new());
    refused(&changed, "an item more");
    changed.subjective.clear();
    refused(&changed, "no item");
    // A hash more, a hash fewer, a byte more, a byte fewer
    for cut in [1, 16, 32] {
        let mut changed = proof.clone();
        changed.siblings.truncate(proof.siblings.len() - cut);
        refused(&changed, &format!("{cut} bytes fewer in the path"));
        let mut changed = proof.clone();
        changed.siblings.extend(vec![0x5a; cut]);
        refused(&changed, &format!("{cut} bytes more in the path"));
    }
    // Every other place, every other number of leaves
    for place in 0..12 {
        for leaves in 0..12 {
            if (place, leaves) != (proof.place, proof.leaves) {
                let mut changed = proof.clone();
                changed.place = place;
                changed.leaves = leaves;
                refused(&changed, &format!("{place} of {leaves}"));
            }
        }
    }
}

/// The header of a proof is the bytes a block's id is the hash of:
/// exactly a packed header, and one without `authCode`.
#[test]
fn the_header_is_held_to_its_exact_packing_and_has_no_auth_code() {
    let case = the_case("the first of nine (the longest path)");
    let (id, proof) = (&case.transaction_id, &case.proof);
    let header: BlockHeader = exact_pssz(&proof.header).unwrap();
    let with_header = |header: Vec<u8>| InclusionProof {
        header,
        ..proof.clone()
    };

    // A header with the code of auth services is a header, and the
    // block's id is the same with it; its bytes are not what that id is
    // the hash of. An empty list of code is no other.
    for code in [
        Vec::new(),
        vec![BlockHeaderCode {
            vmType: 0,
            vmVersion: 0,
            code: b"code".to_vec(),
        }],
    ] {
        let with = BlockHeader {
            authCode: Some(code),
            ..header.clone()
        };
        let packed = psio::to_pssz(&with);
        assert_ne!(packed, proof.header);
        assert_eq!(block_id(&with), case.block_id);
        assert_eq!(packed_header_block_id(&packed).ok(), Some(case.block_id));
        let changed = with_header(packed);
        assert_eq!(inclusion_proof_block(id, &changed), None);
        assert_eq!(
            packed_inclusion_proof_block(id, &psio::to_pssz(&changed)),
            None
        );
    }

    // A header that a reader which skips would take: places more at the
    // end of its fixed part, which hold nothing, up to a sixth that no
    // node knows. (A header has five optional members. Places that stop
    // at the fifth, empty, are no such form: a reader that skips refuses
    // an absent last member that has a place. From the file's header of
    // three places this is the form sixPlacesLastThreeEmpty of
    // block-header-v2.json; from a header whose last place is that of
    // deploymentRoot, as every block's is, sixthEmptyAfterDeploymentRoot.)
    // Not the bytes a header is packed to, so not a header here.
    {
        assert!(header.previousDelta.is_some());
        let mut bytes = proof.header.clone();
        let le32 =
            |bytes: &[u8], at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let fixed = le32(&bytes, 0) as usize;
        let places = (fixed - 152) / 4;
        assert_eq!(fixed, 152 + 4 * places);
        assert_eq!(
            places,
            if header.deploymentRoot.is_some() {
                5
            } else {
                3
            }
        );
        let more = 6 - places;
        // (the length of the fixed part, and each place there is)
        for at in std::iter::once(0).chain((0..places).map(|place| 4 + 152 + 4 * place)) {
            let moved = le32(&bytes, at) + 4 * more as u32;
            bytes[at..at + 4].copy_from_slice(&moved.to_le_bytes());
        }
        let end = (bytes.len() + 4 * more - 4) as u32;
        for _ in 0..more {
            drop(bytes.splice(4 + fixed..4 + fixed, end.to_le_bytes()));
        }
        let read: BlockHeader = psio::from_pssz(&bytes).expect("a reader that skips takes it");
        assert_eq!(read, header);
        assert!(exact_pssz::<BlockHeader>(&bytes).is_err());
        assert_eq!(inclusion_proof_block(id, &with_header(bytes)), None);
    }

    // Bytes that are no header at all
    let mut longer = proof.header.clone();
    longer.push(0);
    for bytes in [Vec::new(), proof.header[..40].to_vec(), longer] {
        let changed = with_header(bytes);
        assert_eq!(inclusion_proof_block(id, &changed), None);
        assert_eq!(
            packed_inclusion_proof_block(id, &psio::to_pssz(&changed)),
            None
        );
    }
}

// ---------------------------------------------------------------------
// The path in one piece

/// The lengths of the hashes of the path of the leaf at `place` of
/// `number` leaves, from the leaf up, by the rule written out: the tree
/// over `[a, b)` of more than one leaf is the node of the trees over
/// `[a, a+k)` and `[a+k, b)`, `k` the largest power of two smaller than
/// `b - a`; a tree over one leaf is the leaf, 32 bytes, and any other a
/// node, 16. In 64 bits, which hold every sum of two 32-bit numbers.
fn lengths_by_the_rule(place: u64, number: u64) -> Option<Vec<usize>> {
    if place >= number {
        return None;
    }
    let length = |leaves: u64| if leaves == 1 { 32 } else { 16 };
    let (mut a, mut b) = (0u64, number);
    let mut down = Vec::new();
    while b - a > 1 {
        let mut k = 1u64;
        while k * 2 < b - a {
            k *= 2;
        }
        if place < a + k {
            down.push(length(b - (a + k)));
            b = a + k;
        } else {
            down.push(length(k));
            a += k;
        }
    }
    down.reverse();
    Some(down)
}

/// For every place of every small tree: the path the tree makes, laid
/// end to end, is cut into that path again, and bytes of any other
/// length are not cut at all.
#[test]
fn a_path_in_one_piece_is_cut_into_the_hashes_its_place_asks_for() {
    let previous = sha256(b"the block before");
    for number in 0..=70u32 {
        let leaves: Vec<Checksum256> = (0..number)
            .map(|i| sha256(&[&b"leaf "[..], &i.to_le_bytes()].concat()))
            .collect();
        for place in 0..number + 3 {
            let what = format!("{place} of {number}");
            let Some(path) = transaction_tree_path(&leaves, place, &previous) else {
                assert!(place >= number, "{what}");
                assert_eq!(transaction_tree_path_lengths(place, number), None, "{what}");
                for length in [0, 16, 32, 48] {
                    assert_eq!(
                        split_transaction_tree_path(place, number, &vec![7; length]),
                        None,
                        "{what}"
                    );
                }
                continue;
            };
            let lengths: Vec<usize> = path.iter().map(|hash| hash.as_bytes().len()).collect();
            assert_eq!(
                lengths_by_the_rule(place.into(), number.into()),
                Some(lengths.clone()),
                "{what}"
            );
            assert_eq!(
                transaction_tree_path_lengths(place, number),
                Some(lengths),
                "{what}"
            );
            let bytes: Vec<u8> = path
                .iter()
                .flat_map(|hash| hash.as_bytes().to_vec())
                .collect();
            assert_eq!(
                split_transaction_tree_path(place, number, &bytes),
                Some(path),
                "{what}"
            );
            // Not exactly as long: a byte, a node or a leaf more or fewer
            for more in [1, 16, 32] {
                let longer = [&bytes[..], &vec![7; more]].concat();
                assert_eq!(
                    split_transaction_tree_path(place, number, &longer),
                    None,
                    "{what}"
                );
                if bytes.len() >= more {
                    let shorter = &bytes[..bytes.len() - more];
                    assert_eq!(
                        split_transaction_tree_path(place, number, shorter),
                        None,
                        "{what}"
                    );
                }
            }
        }
    }
}

/// The same where the numbers need all of their 32 bits: the lengths are
/// the rule's, never a panic and never a length from a number that
/// wrapped. And the paths of `transaction-tree.json` that fold, the four
/// of the largest trees among them, are cut into the hashes the file has.
#[test]
fn a_path_is_cut_as_the_rule_says_up_to_the_largest_number_of_leaves() {
    const HALF: u64 = 1 << 31;
    const MOST: u64 = (1 << 32) - 1;
    let numbers = [
        HALF - 1,
        HALF,
        HALF + 1,
        HALF + 2,
        HALF + (1 << 30),
        MOST - 2,
        MOST - 1,
        MOST,
    ];
    let mut checked = 0;
    let mut longest = 0;
    for number in numbers {
        let places = [
            0,
            1,
            2,
            (1 << 16) - 1,
            1 << 16,
            (1 << 30) - 1,
            1 << 30,
            HALF - 2,
            HALF - 1,
            HALF,
            HALF + 1,
            HALF + (1 << 30) - 1,
            HALF + (1 << 30),
            MOST - 3,
            MOST - 2,
            MOST - 1,
            MOST,
        ];
        for place in places {
            let what = format!("{place} of {number}");
            let by_the_rule = lengths_by_the_rule(place, number);
            assert_eq!(
                transaction_tree_path_lengths(place as u32, number as u32),
                by_the_rule,
                "{what}"
            );
            let Some(lengths) = by_the_rule else {
                assert_eq!(
                    split_transaction_tree_path(place as u32, number as u32, &[]),
                    None,
                    "{what}"
                );
                continue;
            };
            let bytes: Vec<u8> = (0..lengths.iter().sum::<usize>())
                .map(|i| i as u8)
                .collect();
            let path = split_transaction_tree_path(place as u32, number as u32, &bytes)
                .unwrap_or_else(|| panic!("{what}"));
            assert_eq!(
                path.iter()
                    .map(|hash| hash.as_bytes().len())
                    .collect::<Vec<_>>(),
                lengths,
                "{what}"
            );
            assert_eq!(
                path.iter()
                    .flat_map(|hash| hash.as_bytes().to_vec())
                    .collect::<Vec<_>>(),
                bytes,
                "{what}"
            );
            assert_eq!(
                split_transaction_tree_path(place as u32, number as u32, &bytes[1..]),
                None,
                "{what}"
            );
            checked += 1;
            longest = longest.max(lengths.len());
        }
    }
    // (each number with each of the places below it: 95 paths, the
    // longest of 32 hashes)
    assert_eq!(checked, 95);
    assert_eq!(longest, 32);

    let tree = vectors("transaction-tree.json");
    let mut cut = 0;
    let mut of_the_largest = 0;
    for fold in tree["folds"].as_array().unwrap() {
        if fold["folded"].is_null() {
            continue;
        }
        let what = fold["what"].as_str().unwrap();
        let (place, number) = (number_of(fold, "place"), number_of(fold, "numberOfLeaves"));
        let path: Vec<Vec<u8>> = fold["path"]
            .as_array()
            .unwrap()
            .iter()
            .map(|hash| unhex(hash.as_str().unwrap()))
            .collect();
        let cut_path = split_transaction_tree_path(place, number, &path.concat())
            .unwrap_or_else(|| panic!("{what}"));
        assert_eq!(
            cut_path
                .iter()
                .map(|hash| hash.as_bytes().to_vec())
                .collect::<Vec<_>>(),
            path,
            "{what}"
        );
        cut += 1;
        of_the_largest += usize::from(u64::from(number) > HALF);
    }
    assert!(cut >= 15, "{cut}");
    assert_eq!(of_the_largest, 3);
}

// ---------------------------------------------------------------------
// The reply to a push

/// A reply at `block` with `outcome: "ok"`, as the node's two forms have
/// it, for the block and the record of a case of the file.
fn reply_of(case: &Proves, proof: Option<InclusionProof>) -> PushReply {
    PushReply {
        level: "block".into(),
        outcome: "ok".into(),
        id: hex(&case.transaction_id[..]),
        head: None,
        block: Some(PushBlock {
            number: case.header_block_num,
            id: hex(&case.block_id[..]),
        }),
        trace: None,
        error: None,
        refusal: None,
        proof,
    }
}

/// The JSON of that reply as psio's C++ writes it: every member, an
/// absent one `null`, a byte string hex and a hash 64 hex digits. `digits`
/// writes the hex of the proof's bytes.
fn reply_json(case: &Proves, digits: fn(&[u8]) -> String, proof: &str) -> String {
    let record = &case.proof;
    let proof = match proof {
        "the record" => format!(
            r#","proof":{{"place":{},"leaves":{},"subjective":[{}],"siblings":"{}","proofHash":"{}","header":"{}"}}"#,
            record.place,
            record.leaves,
            record
                .subjective
                .iter()
                .map(|item| format!("\"{}\"", digits(item)))
                .collect::<Vec<_>>()
                .join(","),
            digits(&record.siblings),
            digits(&record.proofHash[..]),
            digits(&record.header),
        ),
        other => other.to_string(),
    };
    format!(
        r#"{{"level":"block","outcome":"ok","id":"{}","head":null,"block":{{"number":{},"id":"{}"}},"trace":null,"error":null,"refusal":null{proof}}}"#,
        hex(&case.transaction_id[..]),
        case.header_block_num,
        hex(&case.block_id[..]),
    )
}

/// The members of a reply before the proof, for what must stay as it was.
fn words_of(
    reply: &PushReply,
) -> (
    String,
    String,
    String,
    Option<(u32, String)>,
    Option<String>,
) {
    (
        reply.level.clone(),
        reply.outcome.clone(),
        reply.id.clone(),
        reply
            .block
            .as_ref()
            .map(|block| (block.number, block.id.clone())),
        reply.error.clone(),
    )
}

/// The reply as JSON: the proof is read whichever case its hex is in,
/// and a reply without the member, or with `null` for it, reads as it
/// did.
#[test]
fn the_reply_is_read_from_json_with_the_proof_and_without() {
    for case in proves() {
        let name = &case.name;
        let expected = reply_of(&case, Some(case.proof.clone()));
        let mixed: fn(&[u8]) -> String = |bytes| {
            bytes
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    if i % 2 == 0 {
                        format!("{b:02x}")
                    } else {
                        format!("{b:02X}")
                    }
                })
                .collect()
        };
        for digits in [upper as fn(&[u8]) -> String, hex, mixed] {
            let reply: PushReply = serde_json::from_str(&reply_json(&case, digits, "the record"))
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(reply.proof.as_ref(), Some(&case.proof), "{name}");
            assert_eq!(words_of(&reply), words_of(&expected), "{name}");
            // And what was read is a proof of the block the reply names.
            assert!(check_inclusion_proof(
                &case.transaction_id,
                reply.proof.as_ref().unwrap(),
                &case.block_id
            ));
        }
        // A node that has no proof to give, and a node of before the proof
        for absent in [r#","proof":null"#, ""] {
            let reply: PushReply = serde_json::from_str(&reply_json(&case, hex, absent))
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(reply.proof, None, "{name}");
            assert_eq!(words_of(&reply), words_of(&expected), "{name}");
        }
    }

    // What is not the record is not read as one: the reply is refused
    // whole, and no proof is made up from it.
    let case = the_case("the second of two");
    let good = reply_json(&case, hex, "the record");
    assert!(serde_json::from_str::<PushReply>(&good).is_ok());
    let proof_hash = hex(&case.proof.proofHash[..]);
    let siblings = hex(&case.proof.siblings);
    for (what, from, to) in [
        (
            "a hash of 31 bytes",
            proof_hash.clone(),
            proof_hash[2..].to_string(),
        ),
        (
            "a hash of 33 bytes",
            proof_hash.clone(),
            format!("{proof_hash}00"),
        ),
        ("half a byte", siblings.clone(), siblings[1..].to_string()),
        (
            "a digit that is none",
            siblings.clone(),
            format!("g{}", &siblings[1..]),
        ),
        ("a prefix", siblings.clone(), format!("0x{siblings}")),
        (
            "a place that is no number",
            r#""place":1"#.to_string(),
            r#""place":"one""#.to_string(),
        ),
        (
            "a place of more than 32 bits",
            r#""place":1"#.to_string(),
            r#""place":4294967296"#.to_string(),
        ),
        (
            "no number of leaves",
            r#""leaves":2,"#.to_string(),
            String::new(),
        ),
    ] {
        assert!(good.contains(&from), "{what}");
        let bad = good.replacen(&from, &to, 1);
        assert!(
            serde_json::from_str::<PushReply>(&bad).is_err(),
            "{what}: {bad}"
        );
    }
}

/// When the crate writes a reply as JSON (`--trace-format reply`), the
/// proof's bytes are hex as psio writes bytes in every other twin of a
/// C++ record: upper case. What is written is read back as it was.
#[test]
fn the_reply_is_written_as_json_with_the_hex_psio_writes() {
    let case = the_case("place 37 of 40");
    let reply = reply_of(&case, Some(case.proof.clone()));
    let written = serde_json::to_value(&reply).unwrap();
    let proof = &written["proof"];
    assert_eq!(proof["place"], 37);
    assert_eq!(proof["leaves"], 40);
    assert_eq!(proof["siblings"], upper(&case.proof.siblings));
    assert_eq!(proof["proofHash"], upper(&case.proof.proofHash[..]));
    assert_eq!(proof["header"], upper(&case.proof.header));
    assert_eq!(
        proof["subjective"],
        Value::Array(
            case.proof
                .subjective
                .iter()
                .map(|item| Value::String(upper(item)))
                .collect()
        )
    );
    assert_eq!(proof.as_object().unwrap().len(), 6);
    // (as the bytes of any other twin: an action's data)
    let action = Action {
        rawData: vec![0xab, 0xcd],
        ..Default::default()
    };
    assert_eq!(serde_json::to_value(&action).unwrap()["rawData"], "ABCD");

    let text = serde_json::to_string(&reply).unwrap();
    let read: PushReply = serde_json::from_str(&text).unwrap();
    assert_eq!(read.proof, reply.proof);
    assert_eq!(words_of(&read), words_of(&reply));

    let without = serde_json::to_value(reply_of(&case, None)).unwrap();
    assert!(without["proof"].is_null());
}

/// The reply as a node of before the proof packs it: the same members,
/// and no place for a proof.
#[derive(psio::PsszPack, psio::PsszUnpack)]
struct ReplyBeforeTheProof {
    level: String,
    outcome: String,
    id: String,
    head: Option<PushBlock>,
    block: Option<PushBlock>,
    trace: Option<TransactionTrace>,
    error: Option<String>,
    refusal: Option<PushRefusal>,
}

fn before_the_proof(reply: &PushReply) -> ReplyBeforeTheProof {
    ReplyBeforeTheProof {
        level: reply.level.clone(),
        outcome: reply.outcome.clone(),
        id: reply.id.clone(),
        head: reply.head.clone(),
        block: reply.block.clone(),
        trace: reply.trace.clone(),
        error: reply.error.clone(),
        refusal: reply.refusal.clone(),
    }
}

/// The reply packed: the proof is its last member, the record's own
/// packing as it lies in the file; a reply without one is byte for byte
/// the reply of before, and a reply of before reads.
#[test]
fn the_reply_is_read_packed_with_the_proof_and_without() {
    for case in proves() {
        let name = &case.name;
        let reply = reply_of(&case, Some(case.proof.clone()));
        let packed = psio::to_pssz(&reply);
        // The record lies in the reply as it is packed by itself: the
        // reply's ninth member, from where its place says to the end.
        let le32 = |at: usize| u32::from_le_bytes(packed[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!(le32(0), 9 * 4, "{name}");
        assert_eq!(
            hex(&packed[4 + le32(4 + 8 * 4)..]),
            hex(&case.packed),
            "{name}"
        );
        let read: PushReply = psio::from_pssz(&packed).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(read.proof.as_ref(), Some(&case.proof), "{name}");
        assert_eq!(words_of(&read), words_of(&reply), "{name}");

        // Without a proof: the bytes of a reply of before the proof.
        let without = reply_of(&case, None);
        let before = psio::to_pssz(&before_the_proof(&without));
        assert_eq!(hex(&psio::to_pssz(&without)), hex(&before), "{name}");
        let read: PushReply = psio::from_pssz(&before).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(read.proof, None, "{name}");
        assert_eq!(words_of(&read), words_of(&without), "{name}");
        // And a reader of before the proof reads a reply that has one.
        let old: ReplyBeforeTheProof =
            psio::from_pssz(&packed).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(
            (old.level.as_str(), old.id.as_str()),
            ("block", reply.id.as_str()),
            "{name}"
        );
    }

    // A reply of before whose last member is there: a failed trial.
    let failed = ReplyBeforeTheProof {
        level: "speculative".into(),
        outcome: "trial_failed".into(),
        id: "ab".repeat(32),
        head: Some(PushBlock {
            number: 7,
            id: "cd".repeat(32),
        }),
        block: None,
        trace: None,
        error: Some("account already exists".into()),
        refusal: Some(PushRefusal {
            cause: "service".into(),
            error: PushRefusalError {
                trx_id: "ab".repeat(32),
                action_index: Some(1),
                service: Some("accounts".into()),
                method: Some("newaccount".into()),
                bytes: "6163".into(),
            },
            text: "account already exists".into(),
        }),
    };
    let read: PushReply = psio::from_pssz(&psio::to_pssz(&failed)).unwrap();
    assert_eq!(read.proof, None);
    assert_eq!(read.refusal, failed.refusal);
    assert_eq!(read.error, failed.error);
}

// ---------------------------------------------------------------------
// What the command-line client does with the proof

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

/// A block of `count` transactions as a chain has them, each with the
/// time it was billed, on the block `before`. Its header's `trxHash` is
/// that of the tree over its body.
fn a_block(before: &str, count: u32) -> Block {
    let mut previous = sha256(before.as_bytes());
    previous[..4].copy_from_slice(&699u32.to_be_bytes());
    let proofs: Vec<Vec<Vec<u8>>> = (0..count).map(|i| vec![vec![i as u8; 64]]).collect();
    let mut block = Block {
        header: BlockHeader {
            previous,
            blockNum: 700,
            producer: account("prod"),
            term: 3,
            commitNum: 698,
            ..Default::default()
        },
        transactions: (0..count)
            .map(|i| {
                psio::pssz::Nested::unchecked(psio::to_pssz(&Transaction {
                    tapos: Default::default(),
                    actions: vec![Action {
                        sender: account(if i % 2 == 0 { "alice" } else { "bob" }),
                        service: account("tokens"),
                        method: MethodNumber::from("credit"),
                        rawData: i.to_le_bytes().to_vec(),
                    }],
                    claims: Vec::new(),
                }))
            })
            .collect(),
        subjectiveData: (0..count)
            .map(|i| vec![(1000 + u64::from(i)).to_le_bytes().to_vec()])
            .collect(),
        proofHash: psibase::proof_hash(&proofs),
        proofs: Some(proofs),
        failedEvents: None,
        deltaCommits: None,
    };
    block.header.trxHash = trx_hash(&block).unwrap();
    block
}

/// The proof of the transaction at `place` of `block`, as a node makes
/// it: the path of its leaf, the hashes one after the other.
fn proof_of(block: &Block, place: u32) -> InclusionProof {
    let leaves = transaction_tree_leaves(block).unwrap();
    let path = transaction_tree_path(&leaves, place, &block.header.previous).unwrap();
    InclusionProof {
        place,
        leaves: leaves.len() as u32,
        subjective: block.subjectiveData[place as usize].clone(),
        siblings: path
            .iter()
            .flat_map(|hash| hash.as_bytes().to_vec())
            .collect(),
        proofHash: block.proofHash,
        header: psio::to_pssz(&block.header),
    }
}

/// What a client sends to push the transaction at `place` of `block`:
/// the packed signed transaction.
fn sent(block: &Block, place: u32) -> Vec<u8> {
    psio::to_pssz(&SignedTransaction {
        transaction: block.transactions[place as usize].clone(),
        proofs: vec![vec![place as u8; 64]],
        subjectiveData: None,
    })
}

/// The node's reply at `block`: the transaction `id` is in `block`.
fn reply_for(block: &Block, id: &Checksum256, proof: Option<InclusionProof>) -> PushReply {
    PushReply {
        level: "block".into(),
        outcome: "ok".into(),
        id: hex(&id[..]),
        head: None,
        block: Some(PushBlock {
            number: block.header.blockNum,
            id: hex(&block_id(&block.header)[..]),
        }),
        trace: None,
        error: None,
        refusal: None,
        proof,
    }
}

/// The id of what is sent is the id the block's leaf is made of: the
/// SHA-256 of the transaction's packed bytes inside what is sent, as the
/// block holds them, and of nothing else that is sent with them.
#[test]
fn the_id_of_what_is_sent_is_of_the_transaction_as_the_block_holds_it() {
    let block = a_block("the block before", 5);
    let leaves = transaction_tree_leaves(&block).unwrap();
    for place in 0..5u32 {
        let transaction = &block.transactions[place as usize];
        let id = sent_transaction_id(&sent(&block, place)).unwrap();
        assert_eq!(id, sha256(transaction.bytes()));
        assert_eq!(id, packed_transaction_id(transaction));
        assert_eq!(
            transaction_leaf(
                &id,
                &subjective_data_hash(&block.subjectiveData[place as usize])
            ),
            leaves[place as usize]
        );
        // Other signatures, the same transaction: the same id.
        let signed_again = psio::to_pssz(&SignedTransaction {
            transaction: transaction.clone(),
            proofs: vec![vec![0xee; 65], vec![1, 2, 3]],
            subjectiveData: Some(vec![vec![9; 8]]),
        });
        assert_ne!(signed_again, sent(&block, place));
        assert_eq!(sent_transaction_id(&signed_again).unwrap(), id);
    }
    // What is no signed transaction has no id.
    assert!(sent_transaction_id(&[]).is_err());
    assert!(sent_transaction_id(b"transaction 2").is_err());
    assert!(sent_transaction_id(&sent(&block, 0)[..6]).is_err());
}

/// A reply whose proof shows the transaction that was sent to be in the
/// block the reply names is taken; a reply without a proof is taken as
/// it always was.
#[test]
fn the_client_takes_a_reply_whose_proof_is_of_what_it_sent_and_a_reply_without_one() {
    for count in [1u32, 2, 5, 12] {
        let block = a_block("the block before", count);
        for place in 0..count {
            let id = sent_transaction_id(&sent(&block, place)).unwrap();
            let reply = reply_for(&block, &id, Some(proof_of(&block, place)));
            check_push_reply_proof(&id, &reply)
                .unwrap_or_else(|e| panic!("{place} of {count}: {e}"));
            // The block's id in upper case names the same block.
            let mut shouted = reply.clone();
            shouted.block.as_mut().unwrap().id = upper(&block_id(&block.header)[..]);
            check_push_reply_proof(&id, &shouted).unwrap();
            // A node that gives no proof: nothing to check.
            check_push_reply_proof(&id, &reply_for(&block, &id, None)).unwrap();
        }
    }
    // No proof and no block either: `speculative`, a failure, an expiry.
    let block = a_block("the block before", 2);
    let id = sent_transaction_id(&sent(&block, 0)).unwrap();
    let mut reply = reply_for(&block, &id, None);
    reply.block = None;
    reply.outcome = "expired".into();
    check_push_reply_proof(&id, &reply).unwrap();
}

/// The proof of another transaction of the same block, though it is a
/// proof and of the block the reply names, is an error that names the
/// block. The id that counts is of what was sent: the reply's own `id`
/// word is not looked at.
#[test]
fn the_client_refuses_a_reply_whose_proof_is_of_another_transaction() {
    let block = a_block("the block before", 5);
    let mine = sent_transaction_id(&sent(&block, 1)).unwrap();
    let theirs = sent_transaction_id(&sent(&block, 2)).unwrap();
    let block_id = block_id(&block.header);
    // (it is a proof: of the other transaction)
    assert!(check_inclusion_proof(
        &theirs,
        &proof_of(&block, 2),
        &block_id
    ));

    // The reply names the transaction that was sent and proves another.
    let reply = reply_for(&block, &mine, Some(proof_of(&block, 2)));
    let error = check_push_reply_proof(&mine, &reply)
        .unwrap_err()
        .to_string();
    assert!(error.contains("block 700"), "{error}");
    assert!(error.contains(&hex(&block_id[..])), "{error}");
    assert!(error.contains(&hex(&mine[..])), "{error}");

    // The reply names the transaction it proves, in its `id` word: what
    // was sent is still not shown to be in the block.
    let reply = reply_for(&block, &theirs, Some(proof_of(&block, 2)));
    assert!(check_push_reply_proof(&mine, &reply).is_err());

    // And the other way round: a reply that proves what was sent is
    // taken whatever its `id` word says.
    for word in [
        hex(&theirs[..]),
        "00".repeat(32),
        String::new(),
        "not an id".into(),
    ] {
        let mut reply = reply_for(&block, &mine, Some(proof_of(&block, 1)));
        reply.id = word;
        check_push_reply_proof(&mine, &reply).unwrap();
    }

    // The right place with another transaction's billing, and the other
    // way round: neither is the leaf.
    let mut mixed = proof_of(&block, 1);
    mixed.subjective = block.subjectiveData[2].clone();
    assert!(check_push_reply_proof(&mine, &reply_for(&block, &mine, Some(mixed))).is_err());
    let mut mixed = proof_of(&block, 2);
    mixed.subjective = block.subjectiveData[1].clone();
    assert!(check_push_reply_proof(&mine, &reply_for(&block, &mine, Some(mixed))).is_err());
}

/// A proof of another block than the one the reply names is an error
/// that names the block, though it is a proof of the transaction that
/// was sent.
#[test]
fn the_client_refuses_a_reply_whose_proof_is_of_another_block() {
    // The same transactions on two blocks before: two blocks.
    let named = a_block("the block before", 5);
    let other = a_block("another block before", 5);
    assert_ne!(block_id(&named.header), block_id(&other.header));
    let id = sent_transaction_id(&sent(&named, 3)).unwrap();
    assert_eq!(id, sent_transaction_id(&sent(&other, 3)).unwrap());
    // (it is a proof of the transaction: in the other block)
    assert!(check_inclusion_proof(
        &id,
        &proof_of(&other, 3),
        &block_id(&other.header)
    ));

    let reply = reply_for(&named, &id, Some(proof_of(&other, 3)));
    let error = check_push_reply_proof(&id, &reply).unwrap_err().to_string();
    assert!(error.contains("block 700"), "{error}");
    assert!(
        error.contains(&hex(&block_id(&named.header)[..])),
        "{error}"
    );
    // (and it says which block the proof is of)
    assert!(
        error.contains(&hex(&block_id(&other.header)[..])),
        "{error}"
    );

    // A header changed in one bit of its time: a proof of a block that
    // does not exist.
    let mut proof = proof_of(&named, 3);
    proof.header[41] ^= 1;
    assert!(inclusion_proof_block(&id, &proof).is_some());
    assert!(check_push_reply_proof(&id, &reply_for(&named, &id, Some(proof))).is_err());

    // A record that proves nothing
    let mut proof = proof_of(&named, 3);
    proof.siblings[0] ^= 1;
    assert_eq!(inclusion_proof_block(&id, &proof), None);
    let error = check_push_reply_proof(&id, &reply_for(&named, &id, Some(proof)))
        .unwrap_err()
        .to_string();
    assert!(error.contains("block 700"), "{error}");
}

/// A proof is checked against the block the same reply names: a reply
/// that has a proof and names no block, or names one by what is no id,
/// or by a number that is not its id's, is an error.
#[test]
fn the_client_refuses_a_proof_in_a_reply_that_names_no_block_for_it() {
    let block = a_block("the block before", 3);
    let id = sent_transaction_id(&sent(&block, 0)).unwrap();
    let good = reply_for(&block, &id, Some(proof_of(&block, 0)));
    check_push_reply_proof(&id, &good).unwrap();
    assert_eq!(get_block_num(&block_id(&block.header)), 700);

    let mut reply = good.clone();
    reply.block = None;
    assert!(check_push_reply_proof(&id, &reply).is_err());

    let whole = hex(&block_id(&block.header)[..]);
    for word in [
        String::new(),
        whole[2..].to_string(),
        format!("{whole}00"),
        format!("0x{}", &whole[2..]),
        format!("g{}", &whole[1..]),
    ] {
        let mut reply = good.clone();
        reply.block.as_mut().unwrap().id = word.clone();
        let error = check_push_reply_proof(&id, &reply).unwrap_err().to_string();
        assert!(error.contains("block 700"), "{word}: {error}");
    }

    let mut reply = good.clone();
    reply.block.as_mut().unwrap().number = 701;
    let error = check_push_reply_proof(&id, &reply).unwrap_err().to_string();
    assert!(error.contains("701") && error.contains("700"), "{error}");
}
