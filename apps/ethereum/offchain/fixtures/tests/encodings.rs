//! The encodings under the test chain, against answers known from outside
//! this crate.
use ethbridge_fixtures::{abi, rlp, trie};
use ethrelay_core::trie_value;
use revm::primitives::{address, U256};

/// The empty trie's root, as every Ethereum header without withdrawals
/// has it.
#[test]
fn the_empty_trie_has_the_known_root() {
    assert_eq!(
        hex::encode(trie::root(vec![])),
        "56e81f171bcc55a6ff8345e692c0f86e5b48e01b996cadc001622fb5e363b421"
    );
}

/// Every key of a trie is proven to the validator's own trie reader, in
/// tries whose leaves are long (each node is named by its hash) and short
/// (a leaf is written inside its parent, and must not be listed again).
#[test]
fn every_key_is_proven_to_the_validators_trie_reader() {
    for value_len in [1usize, 5, 31, 32, 80] {
        for count in [1usize, 2, 3, 17, 130, 300] {
            // A block's list: the keys are the RLP of 0, 1, 2, ...
            let items: Vec<Vec<u8>> = (0..count)
                .map(|i| vec![(i % 251) as u8 + 1; value_len])
                .collect();
            let leaves = trie::list(&items);
            let root = trie::root(leaves.clone());
            // Every key of a small trie, every seventh of a large one.
            let step = if count > 20 { 7 } else { 1 };
            for (index, item) in items.iter().enumerate().step_by(step) {
                let key = trie::list_key(index);
                let (proved_root, nodes) = trie::build(leaves.clone(), Some(&key));
                assert_eq!(proved_root, root);
                let nodes: Vec<String> = nodes.iter().map(hex::encode).collect();
                assert_eq!(
                    &trie_value(root.0, &key, &nodes).unwrap_or_else(|e| panic!(
                        "{count} leaves of {value_len} bytes, key {index}: {e}"
                    )),
                    item
                );
            }
        }
    }
}

/// A proof is of its own key and its own trie.
#[test]
fn a_proof_does_not_prove_another_key_or_another_root() {
    let items: Vec<Vec<u8>> = (0..20u8).map(|i| vec![i + 1; 40]).collect();
    let leaves = trie::list(&items);
    let (root, nodes) = trie::build(leaves, Some(&trie::list_key(3)));
    let nodes: Vec<String> = nodes.iter().map(hex::encode).collect();
    assert!(trie_value(root.0, &trie::list_key(3), &nodes).is_ok());
    assert!(trie_value(root.0, &trie::list_key(4), &nodes).is_err());
    assert!(trie_value([7; 32], &trie::list_key(3), &nodes).is_err());
}

#[test]
fn rlp_of_integers_strings_and_lists() {
    assert_eq!(rlp::uint(0u64), [0x80]);
    assert_eq!(rlp::uint(127u64), [0x7f]);
    assert_eq!(rlp::uint(128u64), [0x81, 0x80]);
    assert_eq!(rlp::uint(1024u64), [0x82, 0x04, 0x00]);
    assert_eq!(rlp::bytes(b"dog"), [0x83, b'd', b'o', b'g']);
    assert_eq!(rlp::bytes(&[]), [0x80]);
    assert_eq!(rlp::list(&[]), [0xc0]);
    // The "cat", "dog" list of the RLP specification.
    assert_eq!(
        rlp::list(&[rlp::bytes(b"cat"), rlp::bytes(b"dog")]),
        [0xc8, 0x83, b'c', b'a', b't', 0x83, b'd', b'o', b'g']
    );
    // A string of 56 bytes has a length of its own.
    assert_eq!(rlp::bytes(&[7; 56])[..2], [0xb8, 56]);
}

/// The example of the Solidity ABI specification:
/// `f(uint256,uint32[],bytes10,bytes)` with `(0x123, [0x456, 0x789],
/// "1234567890", "Hello, world!")`.
#[test]
fn abi_of_the_specifications_example() {
    let mut ten = [0u8; 32];
    ten[..10].copy_from_slice(b"1234567890");
    let data = abi::call(
        "f(uint256,uint32[],bytes10,bytes)",
        &[
            abi::uint(0x123u64),
            abi::Value::Array(vec![abi::uint(0x456u64), abi::uint(0x789u64)]),
            abi::Value::Word(ten),
            abi::Value::Bytes(b"Hello, world!".to_vec()),
        ],
    );
    assert_eq!(
        hex::encode(data),
        concat!(
            "8be65246",
            "0000000000000000000000000000000000000000000000000000000000000123",
            "0000000000000000000000000000000000000000000000000000000000000080",
            "3132333435363738393000000000000000000000000000000000000000000000",
            "00000000000000000000000000000000000000000000000000000000000000e0",
            "0000000000000000000000000000000000000000000000000000000000000002",
            "0000000000000000000000000000000000000000000000000000000000000456",
            "0000000000000000000000000000000000000000000000000000000000000789",
            "000000000000000000000000000000000000000000000000000000000000000d",
            "48656c6c6f2c20776f726c642100000000000000000000000000000000000000",
        )
    );
}

/// An ERC-20 transfer, as every wallet sends it.
#[test]
fn abi_of_a_token_transfer() {
    let data = abi::call(
        "transfer(address,uint256)",
        &[
            abi::address(address!("ffcf8fdee72ac11b5c542428b35eef5769c409f0")),
            abi::uint(U256::from(1_000_000u64)),
        ],
    );
    assert_eq!(
        hex::encode(data),
        concat!(
            "a9059cbb",
            "000000000000000000000000ffcf8fdee72ac11b5c542428b35eef5769c409f0",
            "00000000000000000000000000000000000000000000000000000000000f4240",
        )
    );
    // A fixed array of static members is written in place, like a tuple.
    assert_eq!(
        abi::tuple(&[abi::Value::Fixed(vec![abi::uint(1u64), abi::uint(2u64)])]).len(),
        64
    );
}
