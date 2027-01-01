use super::*;
use psibase::{account, sha256, BlockHeader};

/// The `id`-th leaf of the test trees (from 1).
fn leaf(id: u64) -> Leaf {
    Leaf {
        emitter: account!("tokens"),
        key: id.to_le_bytes()[..(id % 9) as usize].to_vec(),
        value: vec![id as u8; (id % 5) as usize],
    }
}

fn hashes(n: u64) -> Vec<Checksum256> {
    (1..=n).map(|id| leaf_hash(&leaf(id))).collect()
}

fn header_with(root: Checksum256, number: u32) -> BlockHeader {
    BlockHeader {
        blockNum: number,
        previous: [7; 32].into(),
        producer: account!("prod"),
        eventMerkleRoot: root,
        ..Default::default()
    }
}

fn receipt_of(n: u64, index: usize, block: u32) -> Receipt {
    let all = hashes(n);
    let header = header_with(root(&all), block);
    Receipt::new(
        &[9; 32].into(),
        &psio::to_pssz(&header),
        &leaf(index as u64 + 1),
        index as u32,
        n as u32,
        &path(&all, index).unwrap(),
    )
    .unwrap()
}

/// The tree is the one both nodes already build for a block's
/// transactions (`psibase::Merkle`), for every count up to 70.
#[test]
fn the_root_is_the_incremental_trees() {
    let all = hashes(70);
    let mut tree = Merkle::default();
    assert_eq!(root(&[]), tree.root());
    assert_eq!(root(&[]), [0u8; 32]);
    for n in 1..=all.len() {
        tree.push_impl(all[n - 1]);
        assert_eq!(root(&all[..n]), tree.root(), "{n} leaves");
    }
}

/// THE WORKED EXAMPLE of `../RECEIPT-FORMAT.md`: the leaf's bytes and
/// its hash.
#[test]
fn the_worked_example() {
    let example = Leaf {
        emitter: account!("tokens"),
        key: b"proven".to_vec(),
        value: vec![1, 2, 3],
    };
    let packed = psio::to_pssz(&example);
    // [fixed size 16][emitter][offset of key][offset of value][key][value]
    assert_eq!(
        hex(&packed),
        "1000000000000000f46aa61f100000001600000070726f76656e010203"
    );
    assert_eq!(
        hex(&leaf_hash(&example)[..]),
        "dd3f9641a068e8cfbc78f253e6b8a8df4be33881701adc63a964885720144eb4"
    );
    let mut preimage = vec![0u8];
    preimage.extend_from_slice(&packed);
    assert_eq!(leaf_hash(&example), sha256(&preimage));
    assert_eq!(psio::from_pssz::<Leaf>(&packed).unwrap(), example);
}

#[test]
fn a_leaf_and_a_node_cannot_be_taken_for_each_other() {
    let l = leaf(3);
    let mut preimage = vec![0u8];
    preimage.extend_from_slice(&psio::to_pssz(&l));
    assert_eq!(leaf_hash(&l), sha256(&preimage));
    let (a, b) = (leaf_hash(&leaf(1)), leaf_hash(&leaf(2)));
    let mut node = vec![1u8];
    node.extend_from_slice(&a[..]);
    node.extend_from_slice(&b[..]);
    assert_eq!(root(&[a, b]), sha256(&node));
    // A node without a sibling goes up as it is: three leaves are not
    // four with the last one twice.
    let c = leaf_hash(&leaf(3));
    assert_eq!(root(&[a, b, c]), Merkle::combine(&root(&[a, b]), &c));
    assert_ne!(root(&[a, b, c]), root(&[a, b, c, c]));
}

/// Every leaf of every tree up to 40 leaves folds up its path to the root,
/// and to nothing else from another place.
#[test]
fn every_path_gives_the_root() {
    for n in 1..=40u64 {
        let all = hashes(n);
        let want = root(&all);
        for index in 0..n as usize {
            let p = path(&all, index).unwrap();
            assert_eq!(
                root_from_path(all[index], index as u64, n, &p),
                Some(want),
                "{index} of {n}"
            );
        }
        assert_eq!(path(&all, n as usize), None);
        assert_eq!(root_from_path(all[0], n, n, &[]), None);
    }
    assert_eq!(root_from_path([1; 32].into(), 0, 0, &[]), None);
}

#[test]
fn a_receipt_verifies_for_0_1_2_3_and_many_events() {
    assert_eq!(root(&[]), [0u8; 32]);
    for n in [1u64, 2, 3, 4, 5, 8, 9, 33] {
        for index in 0..n as usize {
            let receipt = receipt_of(n, index, 12);
            let proven = verify(&receipt).unwrap_or_else(|e| panic!("{index} of {n}: {e}"));
            assert_eq!(proven.leaf, leaf(index as u64 + 1));
            assert_eq!(receipt.event as usize, index);
            assert_eq!(proven.block, 12);
            // The file reads back as itself.
            assert_eq!(Receipt::from_json(&receipt.to_json()), Ok(receipt));
        }
    }
}

#[test]
fn a_tampered_receipt_does_not_verify() {
    let good = receipt_of(5, 2, 12);
    assert!(verify(&good).is_ok());
    let change = |f: &dyn Fn(&mut Receipt)| {
        let mut r = good.clone();
        f(&mut r);
        verify(&r).err()
    };
    // The leaf: its value, its emitter, its key.
    assert_eq!(change(&|r| r.leaf.value = "00".into()), Some(Invalid::Root));
    assert_eq!(
        change(&|r| r.leaf.emitter = "nft".into()),
        Some(Invalid::Root)
    );
    assert_eq!(change(&|r| r.leaf.key = "07".into()), Some(Invalid::Root));
    assert!(matches!(
        change(&|r| r.leaf.key = "00".repeat(65)),
        Some(Invalid::Malformed(_))
    ));
    // The path: a hash changed, one dropped, one added, two swapped.
    assert_eq!(change(&|r| r.path[0] = hex(&[5; 32])), Some(Invalid::Root));
    assert_eq!(
        change(&|r| {
            r.path.pop();
        }),
        Some(Invalid::Path)
    );
    assert_eq!(change(&|r| r.path.push(hex(&[5; 32]))), Some(Invalid::Path));
    assert_eq!(change(&|r| r.path.swap(0, 1)), Some(Invalid::Root));
    // The position.
    assert_eq!(change(&|r| r.event = 3), Some(Invalid::Root));
    assert_eq!(change(&|r| r.event = 5), Some(Invalid::Path));
    assert_eq!(change(&|r| r.count = 4), Some(Invalid::Path));
    assert_eq!(change(&|r| r.count = 2), Some(Invalid::Path));
    // The wrong block: another block's header (whose root is its own), a
    // number or an id that is not the header's.
    let other = receipt_of(4, 1, 13);
    assert_eq!(
        change(&|r| r.block = other.block.clone()),
        Some(Invalid::Root)
    );
    assert_eq!(change(&|r| r.block.number = 13), Some(Invalid::Block));
    assert_eq!(
        change(&|r| r.block.id = other.block.id.clone()),
        Some(Invalid::Block)
    );
    // A header edited to carry the root of this path has another id.
    let forged = Receipt::new(
        &[9; 32].into(),
        &psio::to_pssz(&header_with(root(&hashes(5)), 13)),
        &leaf(3),
        2,
        5,
        &path(&hashes(5), 2).unwrap(),
    )
    .unwrap();
    assert!(
        verify(&forged).is_ok(),
        "a different block that really has this root"
    );
    assert_eq!(
        change(&|r| r.block.header = forged.block.header.clone()),
        Some(Invalid::Block)
    );
    // Not a receipt.
    assert!(matches!(
        change(&|r| r.format = "x".into()),
        Some(Invalid::Malformed(_))
    ));
    assert!(matches!(
        change(&|r| r.block.header.push_str("00")),
        Some(Invalid::Malformed(_))
    ));
    assert!(matches!(
        change(&|r| r.path[0] = "zz".into()),
        Some(Invalid::Malformed(_))
    ));
    assert!(matches!(
        Receipt::from_json("{}"),
        Err(Invalid::Malformed(_))
    ));
}

/// THE COUNT IS NOT IN THE ROOT (`../RECEIPT-FORMAT.md`, "Position"): the
/// third of three leaves has the path of the second of two. Recorded as a
/// fact of the tree as built; whether the root should commit to the count
/// is not decided.
#[test]
fn a_path_alone_does_not_prove_a_position() {
    let all = hashes(3);
    let p = path(&all, 2).unwrap();
    assert_eq!(root_from_path(all[2], 2, 3, &p), Some(root(&all)));
    assert_eq!(root_from_path(all[2], 1, 2, &p), Some(root(&all)));
    // Likewise a receipt's `count` is only how to fold the path: the third
    // of five folds the same way as the third of six, seven or eight.
    let mut receipt = receipt_of(5, 2, 12);
    receipt.count = 8;
    assert!(verify(&receipt).is_ok());
}

/// The vectors another implementation checks itself against
/// (`../vectors/receipts.json`): written by this test when
/// `MERKLE_WRITE_VECTORS` is set, compared otherwise.
#[test]
fn the_published_vectors_are_these() {
    let mut trees = Vec::new();
    for n in [0u64, 1, 2, 3, 4, 5, 7, 8, 9] {
        let all = hashes(n);
        trees.push(serde_json::json!({
            "count": n,
            "leaves": (1..=n).map(|id| { let l = leaf(id); serde_json::json!({
                "emitter": l.emitter.to_string(), "key": hex(&l.key), "value": hex(&l.value),
                "packed": hex(&psio::to_pssz(&l)), "hash": hex(&leaf_hash(&l)[..]) }) }).collect::<Vec<_>>(),
            "root": hex(&root(&all)[..]),
            "paths": (0..n as usize).map(|i| path(&all, i).unwrap().iter().map(|h| hex(&h[..])).collect::<Vec<_>>()).collect::<Vec<_>>(),
        }));
    }
    let good = receipt_of(5, 2, 12);
    let mut bad_leaf = good.clone();
    bad_leaf.leaf.value = "00".into();
    let mut bad_place = good.clone();
    bad_place.event = 3;
    let vectors = serde_json::json!({
        "description": "Merkle receipts (packages/user/Merkle/RECEIPT-FORMAT.md). trees: for each count, the leaves in order (packed: the pssz bytes of the leaf record; hash: sha256(00 || packed)), the root, and each leaf's path from the leaf up. receipts: files and whether they verify.",
        "trees": trees,
        "receipts": [
            { "verifies": true, "receipt": good },
            { "verifies": false, "why": "the leaf's value was changed", "receipt": bad_leaf },
            { "verifies": false, "why": "the event number was changed", "receipt": bad_place },
        ],
    });
    let text = serde_json::to_string_pretty(&vectors).unwrap() + "\n";
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../vectors/receipts.json");
    if std::env::var_os("MERKLE_WRITE_VECTORS").is_some() {
        std::fs::write(file, &text).unwrap();
    }
    assert_eq!(
        std::fs::read_to_string(file).unwrap_or_default(),
        text,
        "vectors/receipts.json is not what this code computes (MERKLE_WRITE_VECTORS=1 writes it)"
    );
    // And they are read back and checked as another implementation would.
    let read: serde_json::Value = serde_json::from_str(&text).unwrap();
    for case in read["receipts"].as_array().unwrap() {
        let receipt: Receipt = serde_json::from_value(case["receipt"].clone()).unwrap();
        assert_eq!(
            verify(&receipt).is_ok(),
            case["verifies"].as_bool().unwrap()
        );
    }
}

/// EVERY CASE OF THE HEADER'S VECTORS (doc/consensus/vectors/
/// block-header-v2.json) through a receipt: made from the header's bytes
/// as a block log has them (with `authCode` where the block had it), a
/// receipt holds `hashed` and the block's id; and a receipt whose header
/// is not those bytes is refused.
#[test]
fn a_receipt_holds_the_bytes_a_block_id_is_the_hash_of() {
    let vectors: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../doc/consensus/vectors/block-header-v2.json"
    ))
    .unwrap();
    let cases = vectors["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 7);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let header = unhex(case["header"].as_str().unwrap()).unwrap();
        let receipt = Receipt::new(&[9; 32].into(), &header, &leaf(1), 0, 1, &[]).unwrap();
        assert_eq!(
            receipt.block.header,
            case["hashed"].as_str().unwrap(),
            "{name}"
        );
        assert_eq!(receipt.block.id, case["id"].as_str().unwrap(), "{name}");
        assert_eq!(
            receipt.block.number as u64,
            case["blockNum"].as_u64().unwrap(),
            "{name}"
        );
        // Its header is `hashed`: the form a verifier takes. (The path is
        // not this header's, so the root is what fails, after the header
        // was taken.)
        assert!(
            matches!(verify(&receipt), Err(Invalid::Root) | Ok(_)),
            "{name}"
        );
        // With the header as the block log has it, where that differs:
        // refused as not the one encoding.
        if case["hasAuthCode"].as_bool().unwrap() {
            let mut other = receipt.clone();
            other.block.header = case["header"].as_str().unwrap().to_string();
            assert!(
                matches!(verify(&other), Err(Invalid::Malformed(_))),
                "{name}"
            );
        }
    }
    assert!(
        Receipt::new(&[9; 32].into(), &[1, 2, 3], &leaf(1), 0, 1, &[]).is_err(),
        "bytes that are not a header"
    );
}
