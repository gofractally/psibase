//! THE RANGE TREE (the design book's `services/relay.md`, "One proof of
//! finality for a range of blocks"; gofractally/psibase#2448).
//!
//! A range is P blocks in a row, P a power of two. A checkpoint block is
//! a block whose number is a multiple of P: the first block after a
//! range. The range tree is a FULL binary tree of P leaves. Leaf `i` is
//! the event root in the header of block `checkpoint - P + i`, as it is:
//! zero for a block with no merkle event, and for a block number the
//! chain does not have (the first range). A node is
//! `sha256(01 || left || right)`. Leaves are not hashed again: the depth
//! is fixed, so a path is exactly log2(P) hashes and the block number
//! gives the turns.
//!
//! In a checkpoint block the merkle service adds one leaf to the block's
//! own event tree: emitter `merkle`, key the checkpoint's block number
//! (four bytes, little-endian), value the range root. Only if a block of
//! the range holds a merkle event that is not itself such a leaf (RL-O28).

use crate::{leaf_hash, Leaf};
use psibase::{AccountNumber, Checksum256, Merkle};

/// The range length a chain has unless it sets another (RL-O22).
pub const DEFAULT_RANGE: u32 = 128;

/// The longest range a chain may set: a path of 16 hashes.
pub const MAX_RANGE: u32 = 1 << 16;

/// The emitter of a range-root leaf.
pub const MERKLE: AccountNumber = AccountNumber::new(psibase::account_raw!("merkle"));

/// Whether `length` can be a range length: a power of two from 2 to
/// [`MAX_RANGE`].
pub fn is_range_length(length: u32) -> bool {
    length.is_power_of_two() && (2..=MAX_RANGE).contains(&length)
}

/// The checkpoint that ends the range block `block` is in: the first
/// multiple of `length` above it.
pub fn checkpoint_after(block: u32, length: u32) -> u64 {
    (block as u64 / length as u64 + 1) * length as u64
}

/// The key of the range-root leaf of a checkpoint.
pub fn range_root_key(checkpoint: u32) -> Vec<u8> {
    checkpoint.to_le_bytes().to_vec()
}

/// The range-root leaf of a checkpoint.
pub fn range_root_leaf(checkpoint: u32, range_root: &Checksum256) -> Leaf {
    Leaf { emitter: MERKLE, key: range_root_key(checkpoint), value: range_root.to_vec() }
}

/// The hash of that leaf, as it lies in the checkpoint block's tree.
pub fn range_root_leaf_hash(checkpoint: u32, range_root: &Checksum256) -> Checksum256 {
    leaf_hash(&range_root_leaf(checkpoint, range_root))
}

/// The root of a full tree over `leaves`, whose number is a power of two.
pub fn range_root(leaves: &[Checksum256]) -> Checksum256 {
    debug_assert!(leaves.len().is_power_of_two());
    if leaves.len() == 1 {
        return leaves[0];
    }
    let half = leaves.len() / 2;
    Merkle::combine(&range_root(&leaves[..half]), &range_root(&leaves[half..]))
}

/// The siblings of leaf `index`, from the leaf up: log2(leaves) hashes.
pub fn range_path(leaves: &[Checksum256], index: usize) -> Option<Vec<Checksum256>> {
    if !leaves.len().is_power_of_two() || index >= leaves.len() {
        return None;
    }
    let mut out = Vec::new();
    let (mut lo, mut hi) = (0usize, leaves.len());
    // From the root down, then reversed.
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if index < mid {
            out.push(range_root(&leaves[mid..hi]));
            hi = mid;
        } else {
            out.push(range_root(&leaves[lo..mid]));
            lo = mid;
        }
    }
    out.reverse();
    Some(out)
}

/// The root a leaf folds up to in a full tree of `2^siblings.len()`
/// leaves, at place `index`. `None` if there is no such place.
pub fn range_fold(leaf: Checksum256, index: u64, siblings: &[Checksum256]) -> Option<Checksum256> {
    if siblings.len() > 32 || index >> siblings.len() != 0 {
        return None;
    }
    let mut hash = leaf;
    for (level, sibling) in siblings.iter().enumerate() {
        hash = if index >> level & 1 == 1 { Merkle::combine(sibling, &hash) } else { Merkle::combine(&hash, sibling) };
    }
    Some(hash)
}

/// THE RANGE TREE AS IT GROWS, one leaf a block: what the merkle service
/// keeps between blocks. At most log2(P) hashes.
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct Growing {
    /// Leaves taken so far.
    pub count: u32,
    /// The roots of the full subtrees so far, largest first.
    pub stack: Vec<Checksum256>,
}

impl Growing {
    /// Takes the root of a full subtree of `2^level` leaves as the next
    /// `2^level` leaves. `count` must be a multiple of `2^level`.
    fn push_subtree(&mut self, root: Checksum256, level: u32) {
        self.push_subtree_with(root, level, &Merkle::combine)
    }

    /// As [`Growing::push`], with the hash of two joined hashes given
    /// (an index service has the node's own SHA-256).
    pub fn push_with(&mut self, leaf: Checksum256, combine: &dyn Fn(&Checksum256, &Checksum256) -> Checksum256) {
        self.push_subtree_with(leaf, 0, combine);
    }

    /// As [`Growing::pad_to`], with the hash of two joined hashes given.
    pub fn pad_to_with(&mut self, target: u32, combine: &dyn Fn(&Checksum256, &Checksum256) -> Checksum256) {
        if self.count >= target {
            return;
        }
        let mut zero = vec![[0u8; 32]];
        while self.count < target {
            let room = (target - self.count).ilog2();
            let level = if self.count == 0 { room } else { room.min(self.count.trailing_zeros()) };
            while zero.len() <= level as usize {
                let last = zero[zero.len() - 1];
                zero.push(combine(&last, &last));
            }
            self.push_subtree_with(zero[level as usize], level, combine);
        }
    }

    fn push_subtree_with(&mut self, root: Checksum256, level: u32, combine: &dyn Fn(&Checksum256, &Checksum256) -> Checksum256) {
        let mut hash = root;
        let mut count = self.count >> level;
        while count & 1 == 1 {
            // A full subtree of the same size is waiting on the left.
            match self.stack.pop() {
                Some(left) => hash = combine(&left, &hash),
                None => break,
            }
            count >>= 1;
        }
        self.stack.push(hash);
        self.count = self.count.wrapping_add(1 << level);
    }

    pub fn push(&mut self, leaf: Checksum256) {
        self.push_subtree(leaf, 0);
    }

    /// Takes zero leaves until `count` is `target`: the blocks with no
    /// merkle event. A whole subtree of zero leaves is taken at once, so
    /// this is at most 2 log2(P) steps however many leaves it stands for.
    pub fn pad_to(&mut self, target: u32) {
        if self.count >= target {
            return;
        }
        // zero[k]: the root of a full tree of 2^k zero leaves.
        let mut zero = vec![[0u8; 32]];
        while self.count < target {
            let room = (target - self.count).ilog2();
            let level = if self.count == 0 { room } else { room.min(self.count.trailing_zeros()) };
            while zero.len() <= level as usize {
                let last = zero[zero.len() - 1];
                zero.push(Merkle::combine(&last, &last));
            }
            self.push_subtree(zero[level as usize], level);
        }
    }

    /// The root, once `count` is the range length (a power of two): the
    /// one subtree left.
    pub fn root(&self) -> Checksum256 {
        self.stack.first().copied().unwrap_or([0u8; 32])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hex;

    fn event_root(block: u32) -> Checksum256 {
        psibase::sha256(&block.to_le_bytes())
    }

    /// The leaves of the range that ends before `checkpoint`: `with` are
    /// the blocks that have a merkle event.
    fn leaves(checkpoint: u32, length: u32, with: &[u32]) -> Vec<Checksum256> {
        (checkpoint - length..checkpoint).map(|block| if with.contains(&block) { event_root(block) } else { [0u8; 32] }).collect()
    }

    /// The tree as the service grows it, a block at a time and skipping
    /// the blocks with no event, is the full tree over all the leaves.
    #[test]
    fn the_growing_tree_is_the_full_tree() {
        for length in [2u32, 4, 8, 128, 1024] {
            for with in [vec![], vec![0], vec![length - 1], vec![0, length - 1], vec![1, 2, length / 2], (0..length).collect::<Vec<_>>()] {
                let checkpoint = length * 3;
                let with: Vec<u32> = with.iter().map(|i| checkpoint - length + i).collect();
                let all = leaves(checkpoint, length, &with);
                let mut growing = Growing::default();
                for (place, leaf) in all.iter().enumerate() {
                    if *leaf != [0u8; 32] {
                        growing.pad_to(place as u32);
                        growing.push(*leaf);
                    }
                }
                growing.pad_to(length);
                assert_eq!(growing.count, length);
                assert_eq!(growing.stack.len(), 1);
                assert_eq!(growing.root(), range_root(&all), "length {length}, events in {with:?}");
            }
        }
    }

    /// Every leaf's path is log2(P) hashes and folds to the root at its
    /// own place and at no other.
    #[test]
    fn a_path_folds_to_the_root_at_its_place_only() {
        let all = leaves(256, 128, &[128, 130, 200, 255]);
        let root = range_root(&all);
        for place in [0usize, 2, 72, 127, 5] {
            let path = range_path(&all, place).unwrap();
            assert_eq!(path.len(), 7);
            assert_eq!(range_fold(all[place], place as u64, &path), Some(root));
            if all[place] != [0u8; 32] {
                assert_ne!(range_fold(all[place], (place as u64 + 1) % 128, &path), Some(root));
            }
            assert_eq!(range_fold(all[place], 128, &path), None, "no such place");
            assert_ne!(range_fold(all[place], place as u64, &path[..6]), Some(root), "a shorter path");
        }
        assert_eq!(range_path(&all, 128), None);
    }

    #[test]
    fn range_lengths_and_checkpoints() {
        for (length, good) in [(0u32, false), (1, false), (2, true), (3, false), (128, true), (65536, true), (131072, false)] {
            assert_eq!(is_range_length(length), good, "{length}");
        }
        assert_eq!(checkpoint_after(0, 128), 128);
        assert_eq!(checkpoint_after(127, 128), 128);
        assert_eq!(checkpoint_after(128, 128), 256, "a checkpoint block is the first block of the next range");
        assert_eq!(checkpoint_after(u32::MAX, 2), 1 << 32);
    }

    /// The vectors another implementation checks itself against
    /// (`../vectors/ranges.json`): written by this test when
    /// `MERKLE_WRITE_VECTORS` is set, compared otherwise.
    #[test]
    fn the_published_range_vectors_are_these() {
        let case = |what: &str, checkpoint: u32, length: u32, with: &[u32], proven: u32| {
            let all = leaves(checkpoint, length, with);
            let root = range_root(&all);
            let place = (proven - (checkpoint - length)) as usize;
            let leaf = range_root_leaf(checkpoint, &root);
            serde_json::json!({
                "what": what,
                "length": length,
                "checkpoint": checkpoint,
                "eventRoots": with.iter().map(|block| serde_json::json!({ "block": block, "root": hex(&all[(block - (checkpoint - length)) as usize]) })).collect::<Vec<_>>(),
                "rangeRoot": hex(&root),
                "path": { "block": proven, "place": place, "siblings": range_path(&all, place).unwrap().iter().map(|h| hex(h)).collect::<Vec<_>>() },
                "rangeRootLeaf": { "emitter": leaf.emitter.to_string(), "key": hex(&leaf.key), "value": hex(&leaf.value), "packed": hex(&psio::to_pssz(&leaf)), "hash": hex(&leaf_hash(&leaf)) },
            })
        };
        let vectors = serde_json::json!({
            "description": "Range trees (services/relay.md, 'One proof of finality for a range of blocks'). A full binary tree of `length` leaves; leaf i is the event root of block checkpoint - length + i, zero for every block not listed in eventRoots; node = sha256(01 || left || right); leaves are not hashed again. path: the siblings of one block's leaf, from the leaf up. rangeRootLeaf: the leaf the merkle service adds in the checkpoint block (key: the checkpoint number, four bytes little-endian; value: the range root; hash: sha256(00 || packed)).",
            "ranges": [
                case("P = 4, one event", 8, 4, &[5], 5),
                case("P = 4, events in the first and last block", 8, 4, &[4, 7], 7),
                case("P = 4, the first range of a chain: blocks 0 and 1 do not exist", 4, 4, &[2, 3], 2),
                case("P = 128, one event", 256, 128, &[200], 200),
                case("P = 128, events in the first and last block", 256, 128, &[128, 255], 128),
                case("P = 128, the first range of a chain", 128, 128, &[2, 3, 64, 127], 127),
            ],
        });
        let text = serde_json::to_string_pretty(&vectors).unwrap() + "\n";
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../vectors/ranges.json");
        if std::env::var_os("MERKLE_WRITE_VECTORS").is_some() {
            std::fs::write(file, &text).unwrap();
        }
        assert_eq!(std::fs::read_to_string(file).unwrap_or_default(), text, "vectors/ranges.json is not what this code computes (MERKLE_WRITE_VECTORS=1 writes it)");
        // Read back and checked as another implementation would.
        let read: serde_json::Value = serde_json::from_str(&text).unwrap();
        for range in read["ranges"].as_array().unwrap() {
            let unhex32 = |v: &serde_json::Value| -> Checksum256 { crate::unhex(v.as_str().unwrap()).unwrap().try_into().unwrap() };
            let (length, checkpoint) = (range["length"].as_u64().unwrap() as u32, range["checkpoint"].as_u64().unwrap() as u32);
            let block = range["path"]["block"].as_u64().unwrap() as u32;
            let leaf = range["eventRoots"].as_array().unwrap().iter().find(|e| e["block"] == block).map_or([0u8; 32], |e| unhex32(&e["root"]));
            let siblings: Vec<Checksum256> = range["path"]["siblings"].as_array().unwrap().iter().map(unhex32).collect();
            assert_eq!(siblings.len() as u32, length.ilog2());
            assert_eq!(range_fold(leaf, (block - (checkpoint - length)) as u64, &siblings), Some(unhex32(&range["rangeRoot"])));
        }
    }
}
