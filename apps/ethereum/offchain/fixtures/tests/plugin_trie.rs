//! THE CLIENT PLUGIN'S OWN TRIE (`client-plugin/src/trie.rs`, the very file:
//! it stands alone, and is read in here), held to `alloy-trie`, which the
//! plugin does not use: the same root, and the same nodes for every item
//! proven, for lists of many lengths and items of many sizes.
//!
//! WHY HERE. The plugin builds a block's receipts trie itself when a
//! person brings their own deposit over, in the wasm, with no library for
//! it. The library is in this workspace alone (with the EVM), so this is
//! where the two are held together.
#[path = "../../../client-plugin/src/trie.rs"]
mod plugin_trie;

use ethbridge_fixtures::trie;
use revm::primitives::keccak256;

fn keccak(data: &[u8]) -> [u8; 32] {
    keccak256(data).0
}

/// A made-up item: `length` bytes that depend on `seed`. (What a trie
/// holds does not matter to its form; how long it is does: a short leaf
/// is written inside its parent.)
fn item(seed: u64, length: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(length);
    let mut block = keccak(&seed.to_be_bytes());
    while out.len() < length {
        out.extend_from_slice(&block);
        block = keccak(&block);
    }
    out.truncate(length);
    out
}

/// A list of `count` items. `sizes`: how long each is, by its place.
fn items(count: usize, sizes: impl Fn(usize) -> usize) -> Vec<Vec<u8>> {
    (0..count)
        .map(|index| item((count * 1_000 + index) as u64, sizes(index)))
        .collect()
}

fn held(list: &[Vec<u8>], prove: Option<usize>) {
    let (root, nodes) = trie::build(trie::list(list), prove.map(trie::list_key).as_deref());
    let built = plugin_trie::list(list, prove, keccak);
    assert_eq!(
        built.root,
        root.0,
        "the root of {} items (proving {prove:?})",
        list.len()
    );
    assert_eq!(
        built.nodes,
        nodes,
        "the nodes that prove item {prove:?} of {}",
        list.len()
    );
}

/// The faults this catches: a key that is not the RLP of the item's place
/// (the item at 0 is under 0x80, which sorts AFTER the items at 1 to 127;
/// from 128 a key is two bytes, from 256 three); a branch, an extension or
/// a leaf written in another form; a node of fewer than 32 bytes named by
/// its hash, or a longer one written inside its parent; a proof that lists
/// a node its parent holds whole, or misses one.
#[test]
fn the_root_and_every_proof_are_alloy_tries_for_lists_of_many_lengths() {
    // Every length up to 40, with every item proven: receipts as long as
    // real ones are (a few hundred bytes).
    for count in 0..=40 {
        let list = items(count, |index| 300 + index % 7);
        held(&list, None);
        for index in 0..count {
            held(&list, Some(index));
        }
    }
    // Round the places where a key grows: 127, 128 (two bytes), 255, 256
    // (three bytes), and a block as full as real ones get.
    for count in [127, 128, 129, 130, 200, 255, 256, 257, 300, 529, 1_100] {
        let list = items(count, |index| 280 + (index * 37) % 900);
        held(&list, None);
        for index in [0, 1, 15, 16, 17, 126, 127, 128, 129, 255, 256, count - 1] {
            if index < count {
                held(&list, Some(index));
            }
        }
    }
}

/// The same for items of every size round the 32 bytes at which a node is
/// named by its hash, and for large ones: an item of a byte, of none, of
/// 31, 32 and 33, of a megabyte's eighth.
#[test]
fn items_short_enough_to_be_written_inside_their_parent_are_and_long_ones_are_not() {
    for size in [
        0usize, 1, 2, 20, 28, 29, 30, 31, 32, 33, 55, 56, 57, 131_072,
    ] {
        for count in [1usize, 2, 3, 16, 17, 18, 130] {
            let list = items(count, |_| size);
            held(&list, None);
            for index in [0, 1, count / 2, count - 1] {
                if index < count {
                    held(&list, Some(index));
                }
            }
        }
    }
    // Mixed: short and long beside each other under one branch.
    for count in [2usize, 5, 17, 40, 200] {
        let list = items(count, |index| [0, 1, 5, 31, 32, 400][index % 6]);
        held(&list, None);
        for index in 0..count {
            held(&list, Some(index));
        }
    }
}

/// What is asked to be proven and is not in the list is not proven: no
/// nodes, and the root is the list's all the same.
#[test]
fn a_place_beyond_the_list_is_not_proven() {
    let list = items(5, |_| 300);
    let built = plugin_trie::list(&list, Some(5), keccak);
    assert_eq!(built.root, trie::root(trie::list(&list)).0);
    assert!(built.nodes.is_empty());
}
