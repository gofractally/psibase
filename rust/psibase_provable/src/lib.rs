//! Provable state: the hash rules, the root of the state tree, and proofs
//! that a key holds a value or that it is absent; and the same for a
//! block's events and a range of blocks.
//!
//! The tree is a binary radix tree over the 160 bits of a path, with no
//! node of one child. The set of (path, value hash) fixes the root, in
//! whatever order the writes came and however a node stores the tree.
//! [`root`] and [`prove`] work on all leaves in memory: they are the rule
//! written plainly, which a node's stored tree is held to.
//!
//! Every input hashed begins with a byte of its own kind, so bytes of one
//! kind are never read as another.

#![no_std]
extern crate alloc;
use alloc::{collections::BTreeMap, vec, vec::Vec};
use sha2::{Digest, Sha256};

/// The first 20 bytes of a SHA-256.
pub type Hash = [u8; 20];

const PATH: u8 = 0x50;
const VALUE: u8 = 0x51;
const LEAF: u8 = 0x52;
const FORK: u8 = 0x53;
const TOP: u8 = 0x55;
const INNER: u8 = 0x56;
const STATE: u8 = 0x57;

/// A tree with no leaf: the state's, a block's events, or a range.
pub const EMPTY: Hash = [0; 20];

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

// A root commits to the number of leaves, and to which tree it is of
fn counted(tree: u8, count: u64, root: &Hash) -> Hash {
    if count == 0 {
        EMPTY
    } else {
        hash(&[&[tree], &count.to_le_bytes(), root])
    }
}

/// The state root, of the hash at the top of a tree of `count` leaves.
pub fn state_root(count: u64, top: &Hash) -> Hash {
    counted(STATE, count, top)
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

/// The leaves of a tree: each path and its value's hash, never [`REMOVED`].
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

fn top_of(leaves: Sorted) -> Hash {
    match leaves {
        [] => EMPTY,
        [(path, value)] => leaf(path, value),
        _ => {
            let (bit, left, right) = split(leaves);
            fork(bit, &top_of(left), &top_of(right))
        }
    }
}

/// The state root of these leaves.
pub fn root(leaves: &Leaves) -> Hash {
    let top = top_of(&leaves.iter().collect::<Vec<_>>());
    state_root(leaves.len() as u64, &top)
}

/// What the tree says of one path: the leaf the path's own bits lead to,
/// and the way from it to the root. If that leaf is another path's, the
/// path has none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Proof {
    /// The leaves of the tree. 0: the rest is zero and empty.
    pub count: u64,
    pub path: Hash,
    pub value: Hash,
    /// The bits of the forks on the way, bit 0 the highest of byte 0.
    pub forks: Hash,
    /// The other child of each, from the leaf up (falling bit).
    pub siblings: Vec<Hash>,
}

pub fn prove(leaves: &Leaves, path: &Hash) -> Proof {
    let sorted: Vec<_> = leaves.iter().collect();
    let mut at = &sorted[..];
    let mut proof = Proof {
        count: leaves.len() as u64,
        ..Proof::default()
    };
    while at.len() > 1 {
        let (bit, left, right) = split(at);
        let (next, other) = if bit_of(path, bit) {
            (right, left)
        } else {
            (left, right)
        };
        proof.forks[bit as usize / 8] |= 0x80 >> (bit % 8);
        proof.siblings.push(top_of(other));
        at = next;
    }
    proof.siblings.reverse();
    if let [(path, value)] = at {
        (proof.path, proof.value) = (**path, **value);
    }
    proof
}

/// What `proof` shows of `path` under the state root `root`:
/// `Some(Some(value hash))`, or `Some(None)` that the path has no leaf, or
/// `None`: it shows nothing. `root` must be known to be a STATE root, as
/// [`state_holds`] makes sure: no leaf is the same zeros in every tree.
pub fn check(root: &Hash, path: &Hash, proof: &Proof) -> Option<Option<Hash>> {
    if proof.count == 0 {
        return (*root == EMPTY && *proof == Proof::default()).then_some(None);
    }
    let top = top_from(path, proof)?;
    (state_root(proof.count, &top) == *root).then(|| (proof.path == *path).then_some(proof.value))
}

// The top of the tree the proof leads to, if it is a proof about `path`
fn top_from(path: &Hash, proof: &Proof) -> Option<Hash> {
    if proof.value == REMOVED {
        return None;
    }
    let mut siblings = proof.siblings.iter();
    let mut at = leaf(&proof.path, &proof.value);
    for bit in (0..160).rev().filter(|&bit| bit_of(&proof.forks, bit)) {
        let right = bit_of(&proof.path, bit);
        // At every fork on the way the path goes the same way as the leaf.
        // Were the path in the tree, that way would end at its own leaf.
        if bit_of(path, bit) != right {
            return None;
        }
        let other = siblings.next()?;
        at = if right {
            fork(bit, other, &at)
        } else {
            fork(bit, &at, other)
        };
    }
    siblings.next().is_none().then_some(at)
}

impl Proof {
    /// The bytes of a proof: the count (8, least significant first), the
    /// path, the value's hash, the forks (20 each), and the siblings, as
    /// many as the forks have bits.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.count.to_le_bytes().to_vec();
        for hash in [&self.path, &self.value, &self.forks]
            .into_iter()
            .chain(&self.siblings)
        {
            out.extend_from_slice(hash);
        }
        out
    }

    /// `None`: not the bytes of a proof.
    pub fn from_bytes(bytes: &[u8]) -> Option<Proof> {
        let (count, hashes) = bytes.split_first_chunk::<8>()?;
        let (hashes, []) = hashes.as_chunks::<20>() else {
            return None;
        };
        let (&[path, value, forks], siblings) = hashes.split_first_chunk()?;
        let bits: u32 = forks.iter().map(|byte| byte.count_ones()).sum();
        (siblings.len() == bits as usize).then(|| Proof {
            count: u64::from_le_bytes(*count),
            path,
            value,
            forks,
            siblings: siblings.to_vec(),
        })
    }
}

/// WHAT A VERIFIER CALLS. Whether the block before the header with this
/// `merkleRoot` left `key` of `account` with `value` (`None`: with none).
/// `events`: the event root of that block. All but `proof` and `events` is
/// what the verifier wants to know, never what a prover told it.
pub fn state_holds(
    merkle_root: &[u8; 32],
    (kind, account, key): (Kind, u64, &[u8]),
    value: Option<&[u8]>,
    proof: &Proof,
    events: &Hash,
) -> bool {
    let path = path(kind, account, key);
    // The state root the proof leads to
    let state = if proof.count == 0 {
        EMPTY
    } else {
        match top_from(&path, proof) {
            Some(top) => state_root(proof.count, &top),
            None => return false,
        }
    };
    self::merkle_root(&state, events) == *merkle_root
        && check(&state, &path, proof) == Some(value.map(value_hash))
}

/// A tree over leaves in the order they came, left subtrees filled first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Ordered {
    /// A block's events; a leaf is [`event`].
    Events = 0x58,
    /// A range of blocks; a leaf is a block's event root, [`EMPTY`] for a
    /// block without events.
    Range = 0x59,
}

/// The leaf of an event.
pub fn event(emitter: u64, key: &[u8], value: &[u8]) -> Hash {
    leaf(&path(Kind::Event, emitter, key), &value_hash(value))
}

fn inner(left: &Hash, right: &Hash) -> Hash {
    hash(&[&[INNER], left, right])
}

// Where a tree of `n` leaves, two or more, parts: the largest power of two
// below `n`
fn left_of(n: u64) -> u64 {
    1 << (n - 1).ilog2()
}

fn ordered_top(leaves: &[Hash]) -> Hash {
    match leaves {
        [] => EMPTY,
        [leaf] => *leaf,
        _ => {
            let (left, right) = leaves.split_at(left_of(leaves.len() as u64) as usize);
            inner(&ordered_top(left), &ordered_top(right))
        }
    }
}

impl Ordered {
    pub fn root(self, leaves: &[Hash]) -> Hash {
        counted(self as u8, leaves.len() as u64, &ordered_top(leaves))
    }

    /// Whether `proof` shows `leaf` at its place under `root`.
    pub fn check(self, root: &Hash, leaf: &Hash, proof: &Place) -> bool {
        self.root_from(leaf, proof) == Some(*root)
    }

    /// The proof of the leaf at `index` (from 0). `None`: there is none.
    pub fn prove(self, mut leaves: &[Hash], index: u64) -> Option<Place> {
        let count = leaves.len() as u64;
        if index >= count {
            return None;
        }
        let (mut at, mut siblings) = (index as usize, vec![]);
        while leaves.len() > 1 {
            let (left, right) = leaves.split_at(left_of(leaves.len() as u64) as usize);
            if at < left.len() {
                siblings.push(ordered_top(right));
                leaves = left;
            } else {
                at -= left.len();
                siblings.push(ordered_top(left));
                leaves = right;
            }
        }
        siblings.reverse();
        Some(Place {
            index,
            count,
            siblings,
        })
    }

    fn root_from(self, leaf: &Hash, proof: &Place) -> Option<Hash> {
        fn top(leaf: &Hash, index: u64, count: u64, siblings: &[Hash]) -> Option<Hash> {
            if count == 1 {
                return siblings.is_empty().then_some(*leaf);
            }
            let (last, rest) = siblings.split_last()?;
            let left = left_of(count);
            Some(if index < left {
                inner(&top(leaf, index, left, rest)?, last)
            } else {
                inner(last, &top(leaf, index - left, count - left, rest)?)
            })
        }
        if proof.index >= proof.count {
            return None;
        }
        let top = top(leaf, proof.index, proof.count, &proof.siblings)?;
        Some(counted(self as u8, proof.count, &top))
    }
}

/// The place of a leaf in an ordered tree, and the way from it to the root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// From 0. In a block's events it is what tells two equal ones apart.
    pub index: u64,
    pub count: u64,
    /// The other side of each join, from the leaf up.
    pub siblings: Vec<Hash>,
}

impl Place {
    /// The place and the count (8 bytes each, least significant first), then
    /// the siblings. Never as long as the bytes of a [`Proof`].
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.index.to_le_bytes().to_vec();
        out.extend_from_slice(&self.count.to_le_bytes());
        out.extend_from_slice(self.siblings.as_flattened());
        out
    }

    /// `None`: not the bytes of a place. Whether the siblings are as many as
    /// the place needs is asked by the check.
    pub fn from_bytes(bytes: &[u8]) -> Option<Place> {
        let (index, rest) = bytes.split_first_chunk::<8>()?;
        let (count, hashes) = rest.split_first_chunk::<8>()?;
        let (siblings, []) = hashes.as_chunks::<20>() else {
            return None;
        };
        (siblings.len() <= 64).then(|| Place {
            index: u64::from_le_bytes(*index),
            count: u64::from_le_bytes(*count),
            siblings: siblings.to_vec(),
        })
    }
}

/// Whether the block before the header with this `merkleRoot` had this event
/// at the place `proof` names. `state`: the state root that block left. Both
/// may come from the prover. To act once for each event, keep the place.
pub fn event_holds(
    merkle_root: &[u8; 32],
    (emitter, key, value): (u64, &[u8], &[u8]),
    proof: &Place,
    state: &Hash,
) -> bool {
    Ordered::Events
        .root_from(&event(emitter, key, value), proof)
        .is_some_and(|events| self::merkle_root(state, &events) == *merkle_root)
}

/// An ordered tree that grows at its end, kept as the roots of its full
/// subtrees: at most one for each bit of the count.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Growing {
    count: u64,
    /// The largest first; the sizes are the bits of `count`
    peaks: Vec<Hash>,
}

impl Growing {
    /// What was kept of one. `None`: not as many hashes as a tree of `count`
    /// has. Which hashes they are is not asked.
    pub fn from_parts(count: u64, peaks: Vec<Hash>) -> Option<Growing> {
        (peaks.len() as u32 == count.count_ones()).then_some(Growing { count, peaks })
    }

    pub fn count(&self) -> u64 {
        self.count
    }

    pub fn peaks(&self) -> &[Hash] {
        &self.peaks
    }

    pub fn push(&mut self, leaf: Hash) {
        self.push_full(leaf, 0);
    }

    // A full subtree of `1 << height` leaves, where `count` is a multiple of
    // that
    fn push_full(&mut self, mut top: Hash, height: u32) {
        for _ in 0..(self.count >> height).trailing_ones() {
            let left = self.peaks.pop().expect("one peak for each bit");
            top = inner(&left, &top);
        }
        self.peaks.push(top);
        self.count += 1 << height;
    }

    /// Adds [`EMPTY`] leaves until there are `count`; none where there are
    /// as many already. The work is by the count's bits, not by the leaves.
    ///
    /// In a range such a leaf says "this block had no event", and nothing says
    /// that a block is yet to come: commit to a padded range only when its
    /// last block has ended.
    pub fn pad_to(&mut self, count: u64) {
        // The root of the full tree of empty leaves of each height
        let mut empty = vec![EMPTY];
        while self.count < count {
            let height = (count - self.count)
                .ilog2()
                .min(self.count.trailing_zeros());
            while empty.len() <= height as usize {
                let last = empty[empty.len() - 1];
                empty.push(inner(&last, &last));
            }
            self.push_full(empty[height as usize], height);
        }
    }

    pub fn root(&self, tree: Ordered) -> Hash {
        let mut peaks = self.peaks.iter().rev();
        let last = peaks.next().copied().unwrap_or(EMPTY);
        let top = peaks.fold(last, |right, left| inner(left, &right));
        counted(tree as u8, self.count, &top)
    }
}
