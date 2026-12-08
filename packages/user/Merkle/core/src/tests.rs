use super::*;
use psibase::{account, sha256, BlockHeader};

fn leaf(id: u64) -> Leaf {
    Leaf { id, service: account!("tokens"), r#type: MethodNumber::from("proven"), data: vec![id as u8; (id % 5) as usize] }
}

fn hashes(n: u64) -> Vec<Checksum256> {
    (1..=n).map(|id| leaf_hash(&leaf(id))).collect()
}

fn header_with(root: Checksum256, number: u32) -> BlockHeader {
    BlockHeader { blockNum: number, previous: [7; 32], producer: account!("prod"), eventMerkleRoot: root, ..Default::default() }
}

fn receipt_of(n: u64, index: usize, block: u32) -> Receipt {
    let all = hashes(n);
    let header = header_with(root(&all), block);
    Receipt::new(&[9; 32], &header, &leaf(index as u64 + 1), index as u32, n as u32, &path(&all, index).unwrap())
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

/// THE EVENT A CHAIN BOOTED FROM HEAD HASHED, before this service
/// existed: a transfer pushed with `PROVE` was the chain's first merkle
/// event, alone in block 64, whose header's `eventMerkleRoot` was this.
/// The leaf here is byte for byte what `events` hashed.
#[test]
fn the_leaf_is_what_the_events_service_hashed() {
    let data = unhex("3E00000001000000007185B64F77D70B007185B64F77D70B007185B64F77D70B0024867FB2021B0D00013E0000003E00000011270000000000005E0000006D00000034656638656330363064633561383238663739653362353839356531303734647265636569707420636865636B2031").unwrap();
    let live = Leaf { id: 1, service: account!("tokens"), r#type: MethodNumber::from("proven"), data };
    assert_eq!(hex(&leaf_hash(&live)), "6499c28b620e4761607434771566b247a0582910d2ee204c58d990574deebbd4");
    // One leaf: the root is the leaf's hash.
    assert_eq!(root(&[leaf_hash(&live)]), leaf_hash(&live));
}

#[test]
fn a_leaf_and_a_node_cannot_be_taken_for_each_other() {
    let l = leaf(3);
    let mut preimage = vec![0u8];
    preimage.extend_from_slice(&psio::to_pssz(&l));
    assert_eq!(leaf_hash(&l), sha256(&preimage));
    let (a, b) = (leaf_hash(&leaf(1)), leaf_hash(&leaf(2)));
    let mut node = vec![1u8];
    node.extend_from_slice(&a);
    node.extend_from_slice(&b);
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
            assert_eq!(root_from_path(all[index], index as u64, n, &p), Some(want), "{index} of {n}");
        }
        assert_eq!(path(&all, n as usize), None);
        assert_eq!(root_from_path(all[0], n, n, &[]), None);
    }
    assert_eq!(root_from_path([1; 32], 0, 0, &[]), None);
}

#[test]
fn a_receipt_verifies_for_0_1_2_3_and_many_events() {
    assert_eq!(root(&[]), [0u8; 32]);
    for n in [1u64, 2, 3, 4, 5, 8, 9, 33] {
        for index in 0..n as usize {
            let receipt = receipt_of(n, index, 12);
            let proven = verify(&receipt).unwrap_or_else(|e| panic!("{index} of {n}: {e}"));
            assert_eq!(proven.leaf, leaf(index as u64 + 1));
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
    // The leaf: its data, its emitter, its type, its number.
    assert_eq!(change(&|r| r.event.data = "00".into()), Some(Invalid::Root));
    assert_eq!(change(&|r| r.event.service = "nft".into()), Some(Invalid::Root));
    assert_eq!(change(&|r| r.event.r#type = "minted".into()), Some(Invalid::Root));
    assert_eq!(change(&|r| r.event.id += 1), Some(Invalid::Root));
    // The path: a hash changed, one dropped, one added, two swapped.
    assert_eq!(change(&|r| r.path[0] = hex(&[5; 32])), Some(Invalid::Root));
    assert_eq!(change(&|r| { r.path.pop(); }), Some(Invalid::Path));
    assert_eq!(change(&|r| r.path.push(hex(&[5; 32]))), Some(Invalid::Path));
    assert_eq!(change(&|r| r.path.swap(0, 1)), Some(Invalid::Root));
    // The position.
    assert_eq!(change(&|r| r.index = 3), Some(Invalid::Root));
    assert_eq!(change(&|r| r.index = 5), Some(Invalid::Path));
    assert_eq!(change(&|r| r.count = 4), Some(Invalid::Path));
    assert_eq!(change(&|r| r.count = 2), Some(Invalid::Path));
    // The wrong block: another block's header (whose root is its own), a
    // number or an id that is not the header's.
    let other = receipt_of(4, 1, 13);
    assert_eq!(change(&|r| r.block = other.block.clone()), Some(Invalid::Root));
    assert_eq!(change(&|r| r.block.number = 13), Some(Invalid::Block));
    assert_eq!(change(&|r| r.block.id = other.block.id.clone()), Some(Invalid::Block));
    // A header edited to carry the root of this path has another id.
    let forged = Receipt::new(&[9; 32], &header_with(root(&hashes(5)), 13), &leaf(3), 2, 5, &path(&hashes(5), 2).unwrap());
    assert!(verify(&forged).is_ok(), "a different block that really has this root");
    assert_eq!(change(&|r| r.block.header = forged.block.header.clone()), Some(Invalid::Block));
    // Not a receipt.
    assert!(matches!(change(&|r| r.format = "x".into()), Some(Invalid::Malformed(_))));
    assert!(matches!(change(&|r| r.block.header.push_str("00")), Some(Invalid::Malformed(_))));
    assert!(matches!(change(&|r| r.path[0] = "zz".into()), Some(Invalid::Malformed(_))));
    assert!(matches!(Receipt::from_json("{}"), Err(Invalid::Malformed(_))));
}

/// THE COUNT IS NOT IN THE ROOT (`../RECEIPT-FORMAT.md`, "Position"): the
/// third of three leaves has the path of the second of two. What names an
/// event is the `id` in its leaf.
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
                "id": l.id, "service": l.service.to_string(), "type": l.r#type.to_string(), "data": hex(&l.data),
                "packed": hex(&psio::to_pssz(&l)), "hash": hex(&leaf_hash(&l)) }) }).collect::<Vec<_>>(),
            "root": hex(&root(&all)),
            "paths": (0..n as usize).map(|i| path(&all, i).unwrap().iter().map(|h| hex(h)).collect::<Vec<_>>()).collect::<Vec<_>>(),
        }));
    }
    let good = receipt_of(5, 2, 12);
    let mut bad_leaf = good.clone();
    bad_leaf.event.data = "00".into();
    let mut bad_place = good.clone();
    bad_place.index = 3;
    let vectors = serde_json::json!({
        "description": "Merkle receipts (packages/user/Merkle/RECEIPT-FORMAT.md). trees: for each count, the leaves in order (packed: the pssz bytes of the leaf record; hash: sha256(00 || packed)), the root, and each leaf's path from the leaf up. live: a leaf and the eventMerkleRoot a chain booted from head put in the header of the block it was alone in. receipts: files and whether they verify.",
        "trees": trees,
        "live": { "id": 1, "service": "tokens", "type": "proven",
            "data": "3e00000001000000007185b64f77d70b007185b64f77d70b007185b64f77d70b0024867fb2021b0d00013e0000003e00000011270000000000005e0000006d00000034656638656330363064633561383238663739653362353839356531303734647265636569707420636865636b2031",
            "root": "6499c28b620e4761607434771566b247a0582910d2ee204c58d990574deebbd4" },
        "receipts": [
            { "verifies": true, "receipt": good },
            { "verifies": false, "why": "the event's data was changed", "receipt": bad_leaf },
            { "verifies": false, "why": "the index was changed", "receipt": bad_place },
        ],
    });
    let text = serde_json::to_string_pretty(&vectors).unwrap() + "\n";
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../vectors/receipts.json");
    if std::env::var_os("MERKLE_WRITE_VECTORS").is_some() {
        std::fs::write(file, &text).unwrap();
    }
    assert_eq!(std::fs::read_to_string(file).unwrap_or_default(), text, "vectors/receipts.json is not what this code computes (MERKLE_WRITE_VECTORS=1 writes it)");
    // And they are read back and checked as another implementation would.
    let read: serde_json::Value = serde_json::from_str(&text).unwrap();
    for case in read["receipts"].as_array().unwrap() {
        let receipt: Receipt = serde_json::from_value(case["receipt"].clone()).unwrap();
        assert_eq!(verify(&receipt).is_ok(), case["verifies"].as_bool().unwrap());
    }
}
