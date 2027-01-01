//! The tree under a block header's `trxHash`
//! (doc/consensus/block-sections.md, section 2).
//!
//! A block's leaves are its transactions in the order they were applied,
//! then its record of failed events if it has one, then its commits to
//! delta sets if it has them. Each leaf is 32 bytes:
//!
//! ```text
//! transaction i   SHA-256( 00 ‖ id of transaction i ‖ SHA-256( list(S[i]) ) )
//! failedEvents    SHA-256( 02 ‖ F )
//! deltaCommits    SHA-256( 03 ‖ P )
//! ```
//!
//! The tree over the leaves `[a, b)` is the leaf itself where it is one
//! leaf. Otherwise, with `k` the largest power of two smaller than
//! `b - a`, it is a node of 16 bytes:
//!
//! ```text
//! node = the first 16 bytes of
//!        SHA-256( 01 ‖ previous ‖ le32(level) ‖ le32(index) ‖ left ‖ right )
//! left  = the tree over [a, a+k)       level = log2(k) + 1
//! right = the tree over [a+k, b)       index = a / 2^level
//! ```
//!
//! `previous` is the header's: the id of the block before. The root is
//! the tree over all the leaves: no bytes for a block without a leaf, the
//! leaf for a block with one, the top node otherwise.
//!
//! Three things are built on that here, each another way round the same
//! tree: [`TransactionTree`] takes the leaves one at a time and keeps a
//! hash for each bit of their number; [`transaction_tree_path`] makes the
//! path of one leaf row by row; [`fold_transaction_tree_path`] folds a
//! path to the root from the leaf's place and the number of leaves alone.
//! The tests hold all three to the definition written out by recursion
//! (`rust/psibase/tests/transaction_tree.rs`).

use crate::{sha256, Checksum256};

/// The first byte of what a leaf or a node is the hash of. It says what
/// the hash is of, so no leaf is a node and no section a transaction.
pub const TRANSACTION_LEAF: u8 = 0x00;
pub const TREE_NODE: u8 = 0x01;
pub const FAILED_EVENTS_LEAF: u8 = 0x02;
pub const DELTA_COMMITS_LEAF: u8 = 0x03;

/// The length of a node of the tree: the first 16 bytes of its SHA-256.
/// It is short on purpose, to keep a path small, and it is why a path
/// is for the sender of the transaction and for nobody else
/// (doc/consensus/block-sections.md, section 2, "What a path is for"). A
/// leaf is a whole SHA-256, 32 bytes.
pub const TREE_NODE_LENGTH: usize = 16;

/// A node of the tree: [`TREE_NODE_LENGTH`] bytes.
pub type TreeNode = [u8; TREE_NODE_LENGTH];

/// What the tree over some leaves is known by: the leaf itself where the
/// tree is over one leaf, a node where it is over more.
///
/// As bytes it is the 32 or the 16 bytes and nothing else: the length
/// says which ([`TreeHash::as_bytes`], [`TreeHash::from_bytes`]). That is
/// the form of a root in what `trxHash` hashes, of either side in what a
/// node hashes, and of each hash of a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TreeHash {
    /// One leaf: 32 bytes.
    Leaf(Checksum256),
    /// A node over two leaves or more: 16 bytes.
    Node(TreeNode),
}

impl TreeHash {
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            TreeHash::Leaf(leaf) => &leaf[..],
            TreeHash::Node(node) => node,
        }
    }

    /// From 32 bytes a leaf, from 16 a node, from any other number none.
    pub fn from_bytes(bytes: &[u8]) -> Option<TreeHash> {
        match bytes.len() {
            32 => Some(TreeHash::Leaf(bytes.try_into().ok()?)),
            TREE_NODE_LENGTH => Some(TreeHash::Node(bytes.try_into().ok()?)),
            _ => None,
        }
    }

    pub fn is_leaf(&self) -> bool {
        matches!(self, TreeHash::Leaf(_))
    }
}

/// `SHA-256( list(S) )` for a transaction's subjective data `S`: the
/// number of items in four bytes, then each item after its length in
/// four, all least significant byte first. A transaction without
/// subjective data has the hash of `00 00 00 00`.
pub fn subjective_data_hash(subjective: &[Vec<u8>]) -> Checksum256 {
    use sha2::Digest;
    let mut hash = sha2::Sha256::new();
    crate::block_id::feed_list(&mut hash, subjective);
    hash.finalize().into()
}

/// The leaf of a transaction, from its id (the SHA-256 of its packed
/// bytes as the block holds them) and [`subjective_data_hash`] of its
/// subjective data: 65 bytes are hashed.
pub fn transaction_leaf(id: &Checksum256, subjective_hash: &Checksum256) -> Checksum256 {
    let mut bytes = [0u8; 65];
    bytes[0] = TRANSACTION_LEAF;
    bytes[1..33].copy_from_slice(&id[..]);
    bytes[33..].copy_from_slice(&subjective_hash[..]);
    sha256(&bytes)
}

fn section_leaf(kind: u8, section: &[u8]) -> Checksum256 {
    use sha2::Digest;
    let mut hash = sha2::Sha256::new();
    hash.update([kind]);
    hash.update(section);
    hash.finalize().into()
}

/// The leaf of a block's record of failed events: of the record's bytes
/// as the block has them. A record of no bytes has a leaf too.
pub fn failed_events_leaf(record: &[u8]) -> Checksum256 {
    section_leaf(FAILED_EVENTS_LEAF, record)
}

/// The leaf of a block's commits to delta sets: of the PSSZ of the list.
pub fn delta_commits_leaf(packed: &[u8]) -> Checksum256 {
    section_leaf(DELTA_COMMITS_LEAF, packed)
}

/// The node at `(level, index)` of the tree of the block after
/// `previous`, over its two sides. After `index` it hashes 64 bytes (two
/// leaves), 32 (two nodes) or 48 (a node and a lone leaf).
pub fn tree_node(
    previous: &Checksum256,
    level: u32,
    index: u32,
    left: &TreeHash,
    right: &TreeHash,
) -> TreeNode {
    use sha2::Digest;
    let mut hash = sha2::Sha256::new();
    hash.update([TREE_NODE]);
    hash.update(previous);
    hash.update(level.to_le_bytes());
    hash.update(index.to_le_bytes());
    hash.update(left.as_bytes());
    hash.update(right.as_bytes());
    let whole: [u8; 32] = hash.finalize().into();
    let mut node = [0u8; TREE_NODE_LENGTH];
    node.copy_from_slice(&whole[..TREE_NODE_LENGTH]);
    node
}

/// The tree as it grows, one leaf at a time: what a producer keeps while
/// it builds a block. It holds one hash for each bit set in the number
/// of leaves taken, so at most 32, and a leaf is never looked at again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransactionTree {
    previous: Checksum256,
    /// Leaves taken so far.
    count: u32,
    /// The trees over the full runs of leaves so far, the largest (and
    /// first) run first: one of `2^j` leaves for each bit `j` of `count`.
    runs: Vec<TreeHash>,
}

impl TransactionTree {
    /// The tree of the block after `previous` (the header's member; 32
    /// zero bytes in a chain's first block), with no leaf yet.
    pub fn new(previous: Checksum256) -> Self {
        TransactionTree {
            previous,
            count: 0,
            runs: Vec::new(),
        }
    }

    pub fn previous(&self) -> &Checksum256 {
        &self.previous
    }

    /// How many leaves were taken.
    pub fn count(&self) -> u32 {
        self.count
    }

    /// Takes the next leaf.
    ///
    /// The number of leaves is a 32-bit number: it panics, with the tree
    /// as it was, when asked for a leaf after the `2^32 - 1`th. No block
    /// can hold so many.
    pub fn push(&mut self, leaf: Checksum256) {
        let count = self
            .count
            .checked_add(1)
            .expect("a block has fewer than 2^32 leaves");
        let mut tree = TreeHash::Leaf(leaf);
        // The leaves before this one, in units of the run `tree` is over.
        let mut before = self.count;
        let mut level = 0;
        while before & 1 == 1 {
            // A full run of the same size waits on the left: the two are
            // the node one level up, and it begins a multiple of its own
            // size from the first leaf.
            let left = self.runs.pop().expect("a run for each bit of the count");
            level += 1;
            before >>= 1;
            tree = TreeHash::Node(tree_node(&self.previous, level, before, &left, &tree));
        }
        self.runs.push(tree);
        self.count = count;
    }

    /// The root over the leaves taken so far: `None` for no leaf, the
    /// leaf for one, the top node for more. The tree goes on growing
    /// after it: at most 31 nodes are hashed here and none is kept.
    pub fn root(&self) -> Option<TreeHash> {
        let mut runs = self.runs.iter().rev();
        // The last run is the tree over the leaves after the run before
        // it. From there to the left: each run is a full left side, of
        // `2^j` leaves for the next bit `j` of the count, and what is to
        // its right is the tree over all that follows it.
        let mut right = *runs.next()?;
        // (A level goes up to 32, for more than 2^31 leaves, and a
        // 32-bit number is not shifted by 32: each shift here is by 31
        // at most, and the bit itself is shifted out by a shift of its
        // own.)
        let lowest = self.count.trailing_zeros();
        let mut above = self.count >> lowest >> 1;
        let mut level = lowest + 1;
        for left in runs {
            let skipped = above.trailing_zeros();
            above = above >> skipped >> 1;
            level += skipped + 1;
            right = TreeHash::Node(tree_node(&self.previous, level, above, left, &right));
        }
        Some(right)
    }
}

/// The path of the leaf at `place`: the other side of every node between
/// the leaf and the root, from the leaf up. A hash of the path is 32
/// bytes where that other side is a lone leaf and 16 where it is a node.
/// The tree of one leaf has the empty path. `None`: there is no such
/// place.
///
/// The whole tree is hashed for one path. (A node that hands out the
/// paths of a block's transactions makes them together.)
pub fn transaction_tree_path(
    leaves: &[Checksum256],
    place: u32,
    previous: &Checksum256,
) -> Option<Vec<TreeHash>> {
    if u32::try_from(leaves.len()).is_err() || place as usize >= leaves.len() {
        return None;
    }
    // Row by row from the leaves: the trees over each `2^level` leaves,
    // the last over what is left. A last tree without another side goes
    // up as it is, and adds nothing to the path.
    let mut row: Vec<TreeHash> = leaves.iter().copied().map(TreeHash::Leaf).collect();
    let mut at = place as usize;
    let mut level = 0;
    let mut path = Vec::new();
    while row.len() > 1 {
        level += 1;
        if let Some(other) = row.get(at ^ 1) {
            path.push(*other);
        }
        row = row
            .chunks(2)
            .enumerate()
            .map(|(index, sides)| match sides {
                [left, right] => {
                    TreeHash::Node(tree_node(previous, level, index as u32, left, right))
                }
                _ => sides[0],
            })
            .collect();
        at >>= 1;
    }
    Some(path)
}

/// The root that `path` folds to for a leaf at `place` of a tree of
/// `number_of_leaves`, in the block after `previous`: what
/// [`transaction_tree_path`] is checked with. A path that folds to a
/// block's root shows that the leaf is in that block at that place.
///
/// `None`, no root at all, when `place` is not below `number_of_leaves`,
/// when the path has another number of hashes than the place and the
/// number give, or when one of them is a leaf where they give a node or
/// a node where they give a leaf.
///
/// The number of leaves is held only as far as it changes the form of
/// the path: leaf 0 of 6 and leaf 0 of 7 have paths of one form, and
/// that path folds to the same root under either number. A tree of one
/// leaf has no node, so its root does not depend on `previous`.
pub fn fold_transaction_tree_path(
    leaf: &Checksum256,
    place: u32,
    number_of_leaves: u32,
    path: &[TreeHash],
    previous: &Checksum256,
) -> Option<TreeHash> {
    if place >= number_of_leaves {
        return None;
    }
    // In 64 bits: the place and the number of leaves are any two 32-bit
    // numbers, a level goes up to 32, and `(at + 1) << level` is up to
    // 2^32.
    let leaves = u64::from(number_of_leaves);
    // `tree` is the tree found so far: it is number `at` of its row, the
    // row of trees over each `2^level` leaves, whose last is number
    // `last`.
    let mut tree = TreeHash::Leaf(*leaf);
    let mut at = u64::from(place);
    let mut last = leaves - 1;
    let mut level = 0u32;
    for other in path {
        if last == 0 {
            // The root was reached with hashes to spare.
            return None;
        }
        if at & 1 == 1 || at == last {
            // A right side. Where it is the last of its row and has
            // nothing to its left there, it goes up as it is until it
            // has; the left side is then a full tree of `2^level` leaves.
            let up = at.trailing_zeros();
            at >>= up;
            last >>= up;
            level += up;
            if other.is_leaf() != (level == 0) {
                return None;
            }
            level += 1;
            at >>= 1;
            last >>= 1;
            tree = TreeHash::Node(tree_node(previous, level, at as u32, other, &tree));
        } else {
            // A full left side. The other side is the tree over the
            // leaves that follow, up to as many again.
            let follow = (leaves - ((at + 1) << level)).min(1u64 << level);
            if other.is_leaf() != (follow == 1) {
                return None;
            }
            level += 1;
            at >>= 1;
            last >>= 1;
            tree = TreeHash::Node(tree_node(previous, level, at as u32, &tree, other));
        }
    }
    // (hashes missing: the root was not reached)
    (last == 0).then_some(tree)
}

/// The lengths of the hashes of the path of the leaf at `place` of a tree
/// of `number_of_leaves`, from the leaf up: 32 where the other side is a
/// lone leaf, 16 ([`TREE_NODE_LENGTH`]) where it is a node. `None`: there
/// is no such place.
///
/// It is the form [`fold_transaction_tree_path`] holds a path to, from
/// the same two numbers and by the same walk, exact for any two 32-bit
/// numbers.
pub fn transaction_tree_path_lengths(place: u32, number_of_leaves: u32) -> Option<Vec<usize>> {
    if place >= number_of_leaves {
        return None;
    }
    // In 64 bits, as the fold: the tree the walk is at is number `at` of
    // its row, the row of trees over each `2^level` leaves, whose last is
    // number `last`.
    let leaves = u64::from(number_of_leaves);
    let mut at = u64::from(place);
    let mut last = leaves - 1;
    let mut level = 0u32;
    let mut lengths = Vec::new();
    while last != 0 {
        let lone = if at & 1 == 1 || at == last {
            // A right side. Where it is the last of its row and has
            // nothing to its left there, it goes up as it is until it
            // has; the other side is then a full tree of `2^level`
            // leaves.
            let up = at.trailing_zeros();
            at >>= up;
            last >>= up;
            level += up;
            level == 0
        } else {
            // A full left side. The other side is the tree over the
            // leaves that follow, up to as many again.
            (leaves - ((at + 1) << level)).min(1u64 << level) == 1
        };
        lengths.push(if lone { 32 } else { TREE_NODE_LENGTH });
        level += 1;
        at >>= 1;
        last >>= 1;
    }
    Some(lengths)
}

/// A path whose hashes lie one after the other, cut into its hashes: the
/// form a proof carries a path in ([`crate::InclusionProof`]). `None` if
/// there is no such place, or the bytes are not exactly as long as the
/// path of that place is ([`transaction_tree_path_lengths`]).
pub fn split_transaction_tree_path(
    place: u32,
    number_of_leaves: u32,
    bytes: &[u8],
) -> Option<Vec<TreeHash>> {
    let lengths = transaction_tree_path_lengths(place, number_of_leaves)?;
    if bytes.len() != lengths.iter().sum::<usize>() {
        return None;
    }
    let mut rest = bytes;
    lengths
        .into_iter()
        .map(|length| {
            let (hash, after) = rest.split_at(length);
            rest = after;
            TreeHash::from_bytes(hash)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tree over a full run of `2^bit` leaves, for a tree whose
    /// state is made by hand: a leaf for bit 0, a node above.
    fn run(bit: u32) -> TreeHash {
        match bit {
            0 => TreeHash::Leaf([0xa0; 32].into()),
            bit => TreeHash::Node([bit as u8; 16]),
        }
    }

    /// The growing tree where the number of leaves needs its 32nd bit.
    /// So many leaves cannot be fed in a test, so the state after them is
    /// made by hand: a run for each bit of the count. What the tree then
    /// does is held to the rule written out: the node over a run of
    /// `2^(level-1)` leaves and what follows it is at `level`, and its
    /// index is the number of its first leaf over `2^level`.
    #[test]
    fn the_growing_tree_counts_to_the_largest_number_of_leaves() {
        let previous: Checksum256 = [0x22; 32].into();
        let node = |level: u32, index: u64, left: &TreeHash, right: &TreeHash| {
            TreeHash::Node(tree_node(&previous, level, index as u32, left, right))
        };

        // 2^31 - 1 leaves: a run for each of the bits 30 to 0. The root
        // is over a run and what follows it, from the last leaf up; the
        // node at `level` begins at leaf 2^31 - 2^level.
        let mut tree = TransactionTree {
            previous,
            count: (1 << 31) - 1,
            runs: (0..31).rev().map(run).collect(),
        };
        let mut root = run(0);
        for level in 2..=31u32 {
            let index = ((1u64 << 31) - (1 << level)) >> level;
            root = node(level, index, &run(level - 1), &root);
        }
        assert_eq!(tree.root(), Some(root));

        // One leaf more: every run is joined with the one before it, up
        // to the one tree over 2^31 leaves, at level 31.
        let leaf: Checksum256 = [0xb1; 32].into();
        tree.push(leaf);
        let mut whole = TreeHash::Leaf(leaf);
        for level in 1..=31u32 {
            let index = ((1u64 << 31) - (1 << level)) >> level;
            whole = node(level, index, &run(level - 1), &whole);
        }
        assert_eq!(tree.count(), 1 << 31);
        assert_eq!(tree.runs, [whole]);
        assert_eq!(tree.root(), Some(whole));

        // And one more, 2^31 + 1: the top node is at level 32, over the
        // 2^31 leaves and the lone last one.
        let last: Checksum256 = [0xb2; 32].into();
        tree.push(last);
        assert_eq!(tree.count(), (1 << 31) + 1);
        let top = node(32, 0, &whole, &TreeHash::Leaf(last));
        assert_eq!(tree.root(), Some(top));
        // Its path is the tree over the leaves before it.
        assert_eq!(
            fold_transaction_tree_path(&last, 1 << 31, (1 << 31) + 1, &[whole], &previous),
            Some(top)
        );

        // 2^32 - 2 leaves, a run for each of the bits 31 to 1, and the
        // last leaf there can be: 2^32 - 1, a run for every bit.
        let mut tree = TransactionTree {
            previous,
            count: u32::MAX - 1,
            runs: (1..32).rev().map(run).collect(),
        };
        tree.push(leaf);
        assert_eq!(tree.count(), u32::MAX);
        assert_eq!(tree.runs.len(), 32);
        let mut root = TreeHash::Leaf(leaf);
        for level in 2..=32u32 {
            let index = ((1u64 << 32) - (1 << level)) >> level;
            root = node(level, index, &run(level - 1), &root);
        }
        assert_eq!(tree.root(), Some(root));
        // The path of that last leaf is the runs, from the smallest.
        let path: Vec<TreeHash> = (1..32).map(run).collect();
        assert_eq!(
            fold_transaction_tree_path(&leaf, u32::MAX - 1, u32::MAX, &path, &previous),
            Some(root)
        );
    }

    #[test]
    fn a_tree_hash_is_its_bytes_and_the_length_says_which() {
        let leaf = TreeHash::Leaf([7; 32].into());
        let node = TreeHash::Node([9; 16]);
        assert_eq!(leaf.as_bytes(), &[7; 32][..]);
        assert_eq!(node.as_bytes(), &[9; 16][..]);
        assert_eq!(TreeHash::from_bytes(&[7; 32]), Some(leaf));
        assert_eq!(TreeHash::from_bytes(&[9; 16]), Some(node));
        for other in [0, 1, 15, 17, 31, 33, 48, 64] {
            assert_eq!(TreeHash::from_bytes(&vec![0; other]), None, "{other}");
        }
    }

    #[test]
    fn what_a_leaf_and_a_node_hash() {
        let id = [0x11; 32];
        let subjective = vec![vec![1, 2, 3, 4, 5, 6, 7, 8], vec![]];
        let list = [
            &[2, 0, 0, 0][..],
            &[8, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8],
            &[0, 0, 0, 0],
        ]
        .concat();
        assert_eq!(list.len(), 20);
        assert_eq!(subjective_data_hash(&subjective), sha256(&list));
        assert_eq!(subjective_data_hash(&[]), sha256(&[0, 0, 0, 0]));
        assert_eq!(
            transaction_leaf(&id.into(), &sha256(&list)),
            sha256(&[&[0x00][..], &id, &sha256(&list)[..]].concat())
        );
        assert_eq!(failed_events_leaf(&[5, 6]), sha256(&[0x02, 5, 6]));
        assert_eq!(failed_events_leaf(&[]), sha256(&[0x02]));
        assert_eq!(delta_commits_leaf(&[5, 6]), sha256(&[0x03, 5, 6]));

        let previous = [0x22; 32];
        let head = [&[0x01][..], &previous, &[3, 0, 0, 0], &[0x05, 0x01, 0, 0]].concat();
        let node = |left: &TreeHash, right: &TreeHash| {
            let hashed = [&head[..], left.as_bytes(), right.as_bytes()].concat();
            (
                tree_node(&previous.into(), 3, 0x105, left, right).to_vec(),
                sha256(&hashed)[..16].to_vec(),
                hashed.len() - head.len(),
            )
        };
        let (leaf, inner) = (
            TreeHash::Leaf([0x33; 32].into()),
            TreeHash::Node([0x44; 16]),
        );
        for (left, right, hashed) in [
            (&leaf, &leaf, 64),
            (&inner, &inner, 32),
            (&inner, &leaf, 48),
        ] {
            let (made, by_hand, length) = node(left, right);
            assert_eq!(made, by_hand);
            assert_eq!(length, hashed);
        }
    }
}
