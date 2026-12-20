//! Merkle-Patricia tries, built by `alloy-trie`: a root, and the nodes that
//! prove one key.
use alloy_trie::{proof::ProofRetainer, HashBuilder, Nibbles};
use revm::primitives::B256;

/// The root of the trie of `leaves` (key, value) and, when `prove` names a
/// key, the nodes from the root down to that key's leaf.
///
/// A proof holds the nodes a parent names BY HASH. A node shorter than 32
/// bytes is written inside its parent instead, so it is not listed again
/// (the root is always listed).
pub fn build(mut leaves: Vec<(Vec<u8>, Vec<u8>)>, prove: Option<&[u8]>) -> (B256, Vec<Vec<u8>>) {
    leaves.sort();
    let target = prove.map(Nibbles::unpack);
    let mut builder = HashBuilder::default()
        .with_proof_retainer(ProofRetainer::new(target.iter().copied().collect()));
    for (key, value) in &leaves {
        builder.add_leaf(Nibbles::unpack(key), value);
    }
    let root = builder.root();
    let nodes = match &target {
        None => vec![],
        Some(target) => builder
            .take_proof_nodes()
            .matching_nodes_sorted(target)
            .into_iter()
            .filter(|(path, node)| path.is_empty() || node.len() >= 32)
            .map(|(_, node)| node.to_vec())
            .collect(),
    };
    (root, nodes)
}

pub fn root(leaves: Vec<(Vec<u8>, Vec<u8>)>) -> B256 {
    build(leaves, None).0
}

/// The trie of a block's list (its transactions, its receipts): the key of
/// the item at `index` is the RLP of `index`.
pub fn list(items: &[Vec<u8>]) -> Vec<(Vec<u8>, Vec<u8>)> {
    items
        .iter()
        .enumerate()
        .map(|(index, item)| (list_key(index), item.clone()))
        .collect()
}

pub fn list_key(index: usize) -> Vec<u8> {
    crate::rlp::uint(index as u64)
}
