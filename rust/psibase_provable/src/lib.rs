//! Provable state: the hash rules, the root of the state tree, and proofs
//! that a key holds a value or that it is absent.
//!
//! The tree is a binary radix tree over the 160 bits of a path, with no
//! node of one child. The set of (path, value hash) fixes the root, in
//! whatever order the writes came and however a node stores the tree.
//! [`root`] and [`prove`] work on all leaves in memory: they are the rule
//! written plainly, which a node's stored tree is held to.
//!
//! Every input hashed begins with a byte of its own kind, so bytes of one
//! kind are never read as another.

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// The first 20 bytes of a SHA-256.
pub type Hash = [u8; 20];

const PATH: u8 = 0x50;
const VALUE: u8 = 0x51;
const LEAF: u8 = 0x52;
const FORK: u8 = 0x53;
const EMPTY: u8 = 0x54;
const TOP: u8 = 0x55;

/// What a path names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// An account's code. Only the node writes it.
    Code = 0,
    /// A row a service keeps provable.
    Row = 1,
    /// A merkle event: in the event tree, never in the state tree.
    Event = 2,
}

fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().into()
}

fn hash(parts: &[&[u8]]) -> Hash {
    sha256(parts)[..20].try_into().unwrap()
}

/// Where a key is in the tree. `key` is last and the rest has a fixed
/// width, so no two (kind, account, key) hash the same bytes.
pub fn path(kind: Kind, account: u64, key: &[u8]) -> Hash {
    hash(&[&[PATH, kind as u8], &account.to_le_bytes(), key])
}

pub fn value_hash(value: &[u8]) -> Hash {
    hash(&[&[VALUE], value])
}

pub fn leaf(path: &Hash, value: &Hash) -> Hash {
    hash(&[&[LEAF], path, value])
}

/// `bit` is the place, from the highest (0), of the first bit in which the
/// paths under `left` (0) and under `right` (1) differ.
pub fn fork(bit: u8, left: &Hash, right: &Hash) -> Hash {
    hash(&[&[FORK, bit], left, right])
}

/// The root of a tree with no leaf.
pub fn empty() -> Hash {
    hash(&[&[EMPTY]])
}

/// What a header carries: the two roots the block before left.
pub fn merkle_root(state: &Hash, events: &Hash) -> [u8; 32] {
    sha256(&[&[TOP], state, events])
}

/// One write of a block: 40 bytes, and one unit of the billing count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: Hash,
    /// The value's hash, or [`REMOVED`].
    pub value: Hash,
}

/// The value hash of an entry that removes its key.
pub const REMOVED: Hash = [0; 20];

/// The last write of each path, by rising path. The entries are not moved:
/// indices are sorted.
pub fn last_writes(entries: &[Entry]) -> Vec<&Entry> {
    let mut order: Vec<usize> = (0..entries.len()).collect();
    // Of one path the latest first, which is the one dedup keeps
    order.sort_unstable_by(|&a, &b| entries[a].path.cmp(&entries[b].path).then(b.cmp(&a)));
    order.dedup_by_key(|i| entries[*i].path);
    order.into_iter().map(|i| &entries[i]).collect()
}

/// The leaves of a tree: each path and its value's hash.
pub type Leaves = BTreeMap<Hash, Hash>;

/// Brings the leaves from what one block left to what the next one left.
pub fn apply(leaves: &mut Leaves, entries: &[Entry]) {
    for entry in last_writes(entries) {
        if entry.value == REMOVED {
            leaves.remove(&entry.path);
        } else {
            leaves.insert(entry.path, entry.value);
        }
    }
}

fn bit_of(path: &Hash, bit: u8) -> bool {
    path[bit as usize / 8] >> (7 - bit % 8) & 1 == 1
}

// The first bit in which two different paths differ
fn first_difference(a: &Hash, b: &Hash) -> u8 {
    let byte = (0..20).find(|&i| a[i] != b[i]).expect("two paths");
    (byte * 8) as u8 + (a[byte] ^ b[byte]).leading_zeros() as u8
}

type Sorted<'a> = &'a [(&'a Hash, &'a Hash)];

// Of two leaves or more, by rising path: the fork they part at
fn split<'a>(leaves: Sorted<'a>) -> (u8, Sorted<'a>, Sorted<'a>) {
    let bit = first_difference(leaves[0].0, leaves[leaves.len() - 1].0);
    let (left, right) = leaves.split_at(leaves.partition_point(|(path, _)| !bit_of(path, bit)));
    (bit, left, right)
}

fn root_of(leaves: Sorted) -> Hash {
    match leaves {
        [] => empty(),
        [(path, value)] => leaf(path, value),
        _ => {
            let (bit, left, right) = split(leaves);
            fork(bit, &root_of(left), &root_of(right))
        }
    }
}

pub fn root(leaves: &Leaves) -> Hash {
    root_of(&leaves.iter().collect::<Vec<_>>())
}

/// The way from a leaf to the root.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Siblings {
    /// The bits of the forks on the way, bit 0 the highest of byte 0.
    pub forks: Hash,
    /// The other child of each, from the leaf up (falling bit).
    pub hashes: Vec<Hash>,
}

impl Siblings {
    // The root the leaf of `path` is under, if the form holds
    fn root(&self, path: &Hash, value: &Hash) -> Option<Hash> {
        if *value == REMOVED {
            return None;
        }
        let mut hashes = self.hashes.iter();
        let mut at = leaf(path, value);
        for bit in (0..160).rev().filter(|&bit| bit_of(&self.forks, bit)) {
            let other = hashes.next()?;
            at = if bit_of(path, bit) {
                fork(bit, other, &at)
            } else {
                fork(bit, &at, other)
            };
        }
        hashes.next().is_none().then_some(at)
    }
}

/// What the tree says of one path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Proof {
    Present {
        value: Hash,
        siblings: Siblings,
    },
    /// The leaf the path's own bits lead to is another one's.
    Absent {
        path: Hash,
        value: Hash,
        siblings: Siblings,
    },
    /// The tree has no leaf.
    Empty,
}

pub fn prove(leaves: &Leaves, path: &Hash) -> Proof {
    let sorted: Vec<_> = leaves.iter().collect();
    let mut at = &sorted[..];
    let mut siblings = Siblings::default();
    while at.len() > 1 {
        let (bit, left, right) = split(at);
        let (next, other) = if bit_of(path, bit) {
            (right, left)
        } else {
            (left, right)
        };
        siblings.forks[bit as usize / 8] |= 0x80 >> (bit % 8);
        siblings.hashes.push(root_of(other));
        at = next;
    }
    siblings.hashes.reverse();
    match at {
        [] => Proof::Empty,
        [(found, value)] if *found == path => Proof::Present {
            value: **value,
            siblings,
        },
        [(found, value), ..] => Proof::Absent {
            path: **found,
            value: **value,
            siblings,
        },
    }
}

/// What `proof` shows of `path` under `root`: `Some(Some(value hash))`, or
/// `Some(None)` that the path has no leaf, or `None`: it shows nothing.
pub fn check(root: &Hash, path: &Hash, proof: &Proof) -> Option<Option<Hash>> {
    match proof {
        Proof::Present { value, siblings } => {
            (siblings.root(path, value)? == *root).then_some(Some(*value))
        }
        Proof::Absent {
            path: found,
            value,
            siblings,
        } => {
            // At every fork on the way the path goes the same way as the
            // leaf found. Were the path in the tree, that way would end at
            // its own leaf.
            let same_way = (0..160)
                .filter(|&bit| bit_of(&siblings.forks, bit))
                .all(|bit| bit_of(found, bit) == bit_of(path, bit));
            (found != path && same_way && siblings.root(found, value)? == *root).then_some(None)
        }
        Proof::Empty => (*root == empty()).then_some(None),
    }
}
