//! THE MERKLE INDEX'S HANDLER, as code with no chain in it
//! (gofractally/psibase#2447, `../../INDEX.md`): what the merkle service
//! does with one index request (`index`) and at the end of every block
//! (`end_block`) once it runs on an index thread.
//!
//! It needs two things of where it runs ([`Host`]): an ordered store that
//! is its own, and a way to report the root of the block's tree. On an
//! index thread those are the service's own database and `indexSetRoot`.
//! Here they are whatever the tests give it.
//!
//! IT CANNOT FAIL on anything it is given or finds: a row that cannot be
//! read is taken as absent, no number can overflow, nothing is required
//! to exist. An index service that traps leaves its event without a leaf
//! and nobody is told.
//!
//! WHAT IS KEPT IN MEMORY: the tree of the block now being indexed
//! ([`Index`]). An instance lives for a block; a new one in the middle of
//! a block builds the tree again from the block's leaf hashes, which are
//! rows.

use crate::index::{self, Store};
use crate::range::{checkpoint_after, is_range_length, range_root_leaf, Growing, DEFAULT_RANGE, MERKLE};
use crate::{partition_root, Leaf};
use psibase::{AccountNumber, Checksum256, Merkle};

/// HOW LONG A PROOF IS KEPT: 30 days from its block's time, for every
/// merkle event (the owner's ruling: one life, no number an emitter
/// states).
pub const LIFE: i64 = 30 * 86_400;

/// The key of the index request by which the merkle service sets its own
/// range length (emitter `merkle`; the value is the length, 4 bytes,
/// little-endian). It makes no leaf.
pub const RANGE_KEY: &[u8] = b"range";

/// Where the handler runs.
pub trait Host: Store {
    /// Reports the root of the block's tree as it now stands.
    fn set_root(&mut self, root: Checksum256);

    /// SHA-256. The service gives the node's own (`psibase::host_sha256`:
    /// the CPU's instructions, where compiled code in wasm hashes many
    /// times slower); anything else may leave this as it is. Every hash
    /// the handler makes goes through here: the leaf, the block's tree,
    /// the range tree.
    fn sha256(data: &[u8]) -> Checksum256
    where
        Self: Sized,
    {
        psibase::sha256(data)
    }
}

/// `sha256(00 || pssz(leaf))`, as [`crate::leaf_hash`].
fn leaf_hash_by<H: Host>(leaf: &Leaf) -> Checksum256 {
    let mut data = vec![0u8];
    data.extend_from_slice(&psio::to_pssz(leaf));
    H::sha256(&data)
}

/// `sha256(01 || left || right)`, as `psibase::Merkle::combine`.
fn combine_by<H: Host>(left: &Checksum256, right: &Checksum256) -> Checksum256 {
    let mut data = [0u8; 65];
    data[0] = 1;
    data[1..33].copy_from_slice(left);
    data[33..].copy_from_slice(right);
    H::sha256(&data)
}

/// As `psibase::Merkle::push_impl`.
fn push_by<H: Host>(tree: &mut Merkle, hash: Checksum256) {
    tree.stack.push(hash);
    let mut x = tree.i;
    while x & 1 != 0 && tree.stack.len() >= 2 {
        let right = tree.stack.pop().unwrap();
        let left = tree.stack.last_mut().unwrap();
        *left = combine_by::<H>(left, &right);
        x >>= 1;
    }
    tree.i += 1;
}

/// As `psibase::Merkle::root`.
fn root_by<H: Host>(tree: &Merkle) -> Checksum256 {
    let mut nodes = tree.stack.iter().rev();
    let Some(last) = nodes.next() else { return [0u8; 32] };
    let mut result = *last;
    for node in nodes {
        result = combine_by::<H>(node, &result);
    }
    result
}

// The handler's rows, after the index's three (`index.rs`). Numbers are
// big-endian in keys.
const HASH: u8 = 3; // (block, event) -> emitter, leaf hash
const BLOCK: u8 = 4; // block -> how many leaves its tree has
const LENGTH: u8 = 5; // () -> the range length
const RANGE: u8 = 6; // checkpoint -> the range that ends there, growing
const RANGE_LEAF: u8 = 7; // block -> its root, if not zero
const RANGE_ROOT: u8 = 8; // checkpoint -> its range's length and root

fn key1(table: u8, number: u32) -> [u8; 5] {
    let mut k = [table; 5];
    k[1..].copy_from_slice(&number.to_be_bytes());
    k
}

fn key2(table: u8, block: u32, event: u32) -> [u8; 9] {
    let mut k = [table; 9];
    k[1..5].copy_from_slice(&block.to_be_bytes());
    k[5..].copy_from_slice(&event.to_be_bytes());
    k
}

/// A leaf's hash, with whose leaf it is: what anyone may be shown of an
/// event, and what a block's paths are made from.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct Hashed {
    pub emitter: AccountNumber,
    pub hash: Checksum256,
}

/// A range that is growing: the tree of its blocks' roots so far, and
/// whether it holds a merkle event that is not a range-root leaf.
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct Range {
    pub flagged: bool,
    pub tree: Growing,
}

/// A checkpoint that has a range-root leaf: its range's length and root.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct RangeRoot {
    pub length: u32,
    pub root: Checksum256,
}

fn read<T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>, S: Store>(store: &S, key: &[u8]) -> Option<T> {
    store.get(key).and_then(|bytes| psio::from_pssz::<T>(&bytes).ok())
}

/// The range length in force: the one set, or 128.
pub fn range_length<S: Store>(store: &S) -> u32 {
    match read::<u32, S>(store, &[LENGTH]) {
        Some(length) if is_range_length(length) => length,
        _ => DEFAULT_RANGE,
    }
}

/// How many leaves the tree of `block` has.
pub fn count<S: Store>(store: &S, block: u32) -> u32 {
    read::<u32, S>(store, &key1(BLOCK, block)).unwrap_or(0)
}

/// The hash of leaf `event` of `block`, and whose it is.
pub fn hashed<S: Store>(store: &S, block: u32, event: u32) -> Option<Hashed> {
    read(store, &key2(HASH, block, event))
}

/// The root of `block`, if it had one that is not zero and is still kept.
pub fn range_leaf<S: Store>(store: &S, block: u32) -> Option<Checksum256> {
    read(store, &key1(RANGE_LEAF, block))
}

/// The range root of `checkpoint`, if it has a range-root leaf still kept.
pub fn range_root<S: Store>(store: &S, checkpoint: u32) -> Option<RangeRoot> {
    read(store, &key1(RANGE_ROOT, checkpoint))
}

/// The tree of the block being indexed.
struct Open {
    block: u32,
    tree: Merkle,
}

/// THE HANDLER'S MEMORY: the tree of the block being indexed. Nothing in
/// it is needed: it is built again from rows whenever it is not for the
/// block at hand.
#[derive(Default)]
pub struct Index {
    open: Option<Open>,
}

impl Index {
    pub fn new() -> Index {
        Index::default()
    }

    /// The tree of `block`: the one in memory, or built from the block's
    /// leaf hashes (a new instance in the middle of a block), or empty.
    fn tree<H: Host>(&mut self, host: &H, block: u32) -> &mut Merkle {
        if self.open.as_ref().map(|open| open.block) != Some(block) {
            let mut tree = Merkle::default();
            for event in 0..count(host, block) {
                // A hash that cannot be read is a zero leaf: the places
                // after it stay where they were.
                push_by::<H>(&mut tree, hashed(host, block, event).map_or([0u8; 32], |row| row.hash));
            }
            self.open = Some(Open { block, tree });
        }
        &mut self.open.as_mut().unwrap().tree
    }

    /// Drops up to two expired events, with every row the handler keeps
    /// of them: at most seven removals an event.
    fn drop_expired<H: Host>(host: &mut H, now: i64) {
        for gone in index::drop_expired(host, now) {
            host.remove(&key2(HASH, gone.block, gone.event));
            // The block's last leaf: nothing of the block is kept now.
            if gone.event.checked_add(1) == Some(count(host, gone.block)) {
                host.remove(&key1(BLOCK, gone.block));
                host.remove(&key1(RANGE_LEAF, gone.block));
            }
            if gone.emitter == MERKLE && gone.key.len() == 4 {
                let checkpoint = u32::from_le_bytes([gone.key[0], gone.key[1], gone.key[2], gone.key[3]]);
                host.remove(&key1(RANGE_ROOT, checkpoint));
            }
        }
    }

    /// Appends a leaf to the block's tree and keeps its rows. Returns its
    /// place and the tree's root after it.
    fn append<H: Host>(&mut self, host: &mut H, block: u32, time: i64, leaf: &Leaf) -> (u32, Checksum256) {
        let hash = leaf_hash_by::<H>(leaf);
        let tree = self.tree(host, block);
        let place = tree.i as u32;
        push_by::<H>(tree, hash);
        let (leaves, root) = (tree.i, root_by::<H>(tree));
        index::keep(host, block, place, leaf, time.saturating_add(LIFE));
        host.put(&key2(HASH, block, place), &psio::to_pssz(&Hashed { emitter: leaf.emitter, hash }));
        host.put(&key1(BLOCK, block), &psio::to_pssz(&(place.wrapping_add(1))));
        (place, partition_root(leaves, root))
    }

    /// ONE INDEX REQUEST: the node's call `index(emitter, key, value,
    /// eventNum, gas, blockNum, blockTime)`, less what the handler has no
    /// use for. `time` is the block's, in seconds.
    ///
    /// Drops up to two expired events; forms the leaf (emitter, key,
    /// value); appends it to the block's tree; keeps the event, its key
    /// index, its expiry and its leaf hash; marks the range the block is
    /// in as holding an event; and reports the root. Returns the leaf's
    /// place in the block's tree, or nothing when no leaf was made.
    ///
    /// No leaf is made of a tombstone (`value` absent), nor of the merkle
    /// service's own request that sets the range length.
    pub fn index<H: Host>(&mut self, host: &mut H, emitter: AccountNumber, key: &[u8], value: Option<&[u8]>, block: u32, time: i64) -> Option<u32> {
        let value = value?;
        if emitter == MERKLE && key == RANGE_KEY {
            Self::set_range(host, value);
            return None;
        }
        Self::drop_expired(host, time);
        let leaf = Leaf { emitter, key: key.to_vec(), value: value.to_vec() };
        let (place, root) = self.append(host, block, time, &leaf);

        // The range this block is in now holds an event that is not a
        // range-root leaf: its checkpoint gets one.
        let checkpoint = checkpoint_after(block, range_length(host));
        if checkpoint <= u32::MAX as u64 {
            let at = key1(RANGE, checkpoint as u32);
            let mut range = read::<Range, H>(host, &at).unwrap_or_default();
            if !range.flagged {
                range.flagged = true;
                host.put(&at, &psio::to_pssz(&range));
            }
        }
        host.set_root(root);
        Some(place)
    }

    /// The range length changes. A range that is growing is given up: its
    /// events get no checkpoint. So this is for a chain's set-up.
    fn set_range<H: Host>(host: &mut H, value: &[u8]) {
        let Ok(bytes) = <[u8; 4]>::try_from(value) else { return };
        let length = u32::from_le_bytes(bytes);
        if !is_range_length(length) {
            return;
        }
        host.put(&[LENGTH], &psio::to_pssz(&length));
        // At most two ranges grow at once: the one a checkpoint block is
        // about to end and the one after it.
        for _ in 0..2 {
            let Some((key, _)) = host.first_from(&[RANGE], &[RANGE]) else { break };
            host.remove(&key);
        }
    }

    /// THE END OF A BLOCK: the node's call `endBlock(blockNum,
    /// blockTime)`, in every block, after the block's last event.
    ///
    /// In a checkpoint block (its number a multiple of the range length)
    /// whose range held an event that is not a range-root leaf: the range
    /// root is made, and the range-root leaf (emitter `merkle`, key the
    /// checkpoint's number, value the range root) is appended to this
    /// block's tree as its LAST leaf, and the root is reported again.
    ///
    /// Then, if the block's root is not zero, it is taken into the range
    /// the block is in. In a block of a range with no event this reads
    /// two rows (three in a checkpoint block) and writes nothing.
    pub fn end_block<H: Host>(&mut self, host: &mut H, block: u32, time: i64) {
        let length = range_length(host);
        if block % length == 0 {
            let at = key1(RANGE, block);
            if let Some(mut ended) = read::<Range, H>(host, &at) {
                host.remove(&at);
                if ended.flagged && ended.tree.count <= length {
                    ended.tree.pad_to_with(length, &combine_by::<H>);
                    let root = ended.tree.root();
                    let (_, block_root) = self.append(host, block, time, &range_root_leaf(block, &root));
                    host.put(&key1(RANGE_ROOT, block), &psio::to_pssz(&RangeRoot { length, root }));
                    host.set_root(block_root);
                }
            }
        }
        // The block's root, into the range the block is in.
        let leaves = count(host, block);
        if leaves == 0 {
            self.open = None;
            return;
        }
        let root = partition_root(leaves as u64, root_by::<H>(self.tree(host, block)));
        self.open = None;
        if root == [0u8; 32] {
            return;
        }
        host.put(&key1(RANGE_LEAF, block), &psio::to_pssz(&root));
        let ends = checkpoint_after(block, length);
        if ends > u32::MAX as u64 {
            return;
        }
        let place = block % length;
        let at = key1(RANGE, ends as u32);
        let mut range = read::<Range, H>(host, &at).unwrap_or_default();
        if range.tree.count > place {
            // Not a tree this block can follow: begun again.
            range.tree = Growing::default();
        }
        range.tree.pad_to_with(place, &combine_by::<H>);
        range.tree.push_with(root, &combine_by::<H>);
        host.put(&at, &psio::to_pssz(&range));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{latest, lookup, Found};
    use crate::range::range_root_leaf_hash;
    use crate::leaf_hash;
    use psibase::account;
    use std::collections::BTreeMap;

    /// A host in memory: the rows, the roots reported, and how many puts
    /// and removals were made.
    #[derive(Default)]
    struct Mem {
        rows: BTreeMap<Vec<u8>, Vec<u8>>,
        roots: Vec<Checksum256>,
        puts: usize,
        removals: usize,
        reads: std::cell::Cell<usize>,
    }
    impl Store for Mem {
        fn get(&self, key: &[u8]) -> Option<Vec<u8>> {
            self.reads.set(self.reads.get() + 1);
            self.rows.get(key).cloned()
        }
        fn put(&mut self, key: &[u8], value: &[u8]) {
            self.puts += 1;
            self.rows.insert(key.to_vec(), value.to_vec());
        }
        fn remove(&mut self, key: &[u8]) {
            self.removals += 1;
            self.rows.remove(key);
        }
        fn first_from(&self, key: &[u8], prefix: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
            self.reads.set(self.reads.get() + 1);
            self.rows.range(key.to_vec()..).next().filter(|(k, _)| k.starts_with(prefix)).map(|(k, v)| (k.clone(), v.clone()))
        }
        fn last_under(&self, prefix: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
            self.rows.iter().rev().find(|(k, _)| k.starts_with(prefix)).map(|(k, v)| (k.clone(), v.clone()))
        }
    }
    impl Host for Mem {
        fn set_root(&mut self, root: Checksum256) {
            self.roots.push(root);
        }
    }
    impl Mem {
        fn table(&self, table: u8) -> usize {
            self.rows.keys().filter(|k| k[0] == table).count()
        }
        fn root(&self) -> Checksum256 {
            self.roots.last().copied().unwrap_or([0u8; 32])
        }
    }

    const ALICE: AccountNumber = account!("alice");
    const T: i64 = 1_800_000_000;
    const RANGE_4: u32 = 4;

    fn value(n: u32) -> Vec<u8> {
        n.to_le_bytes().repeat(8)
    }

    /// A host whose range length is 4, set as the service will set it.
    fn host() -> (Index, Mem) {
        let (mut index, mut host) = (Index::new(), Mem::default());
        assert_eq!(index.index(&mut host, MERKLE, RANGE_KEY, Some(&RANGE_4.to_le_bytes()), 1, T), None);
        assert_eq!(range_length(&host), RANGE_4);
        (index, host)
    }

    /// The blocks `from..=to`, each ended, with `events(block)` events in
    /// each. Returns each block's root as last reported in it.
    fn run(index: &mut Index, host: &mut Mem, from: u32, to: u32, events: impl Fn(u32) -> u32) -> BTreeMap<u32, Checksum256> {
        let mut roots = BTreeMap::new();
        for block in from..=to {
            host.roots.clear();
            for n in 0..events(block) {
                index.index(host, ALICE, &n.to_le_bytes(), Some(&value(block * 100 + n)), block, T + block as i64);
            }
            index.end_block(host, block, T + block as i64);
            roots.insert(block, host.root());
        }
        roots
    }

    #[test]
    fn an_insert_makes_the_leaf_appends_it_keeps_its_rows_and_reports_the_root() {
        let (mut index, mut host) = host();
        let mut hashes = Vec::new();
        for n in 0..5u32 {
            let leaf = Leaf { emitter: ALICE, key: vec![n as u8], value: value(n) };
            assert_eq!(index.index(&mut host, ALICE, &leaf.key, Some(&leaf.value), 9, T), Some(n));
            hashes.push(leaf_hash(&leaf));
            // THE ROOT AFTER EVERY INSERT: the root of the leaves so far.
            assert_eq!(host.roots.len(), n as usize + 1);
            assert_eq!(host.root(), partition_root(n as u64 + 1, crate::root(&hashes)));
            assert_eq!(hashed(&host, 9, n), Some(Hashed { emitter: ALICE, hash: hashes[n as usize] }));
            assert_eq!(lookup(&host, T, 9, n), Found::Kept(leaf.clone()));
            assert_eq!(latest(&host, ALICE, &leaf.key), Some((9, n)));
        }
        assert_eq!(count(&host, 9), 5);
        // One row a event in each of the four tables, and the block's count.
        assert_eq!((host.table(0), host.table(1), host.table(2), host.table(HASH), host.table(BLOCK)), (5, 5, 5, 5, 1));
        // An event lives 30 days from its block's time, to the second.
        assert_eq!(lookup(&host, T + LIFE - 1, 9, 0), Found::Kept(Leaf { emitter: ALICE, key: vec![0], value: value(0) }));
        assert_eq!(lookup(&host, T + LIFE, 9, 0), Found::Expired);
    }

    #[test]
    fn a_tombstone_makes_no_leaf_and_the_range_request_only_from_merkle_sets_the_length() {
        let (mut index, mut host) = host();
        assert_eq!(index.index(&mut host, ALICE, b"k", None, 5, T), None);
        assert!(host.roots.is_empty());
        assert_eq!(count(&host, 5), 0);
        // From anyone else it is an event like any other.
        assert_eq!(index.index(&mut host, ALICE, RANGE_KEY, Some(&8u32.to_le_bytes()), 5, T), Some(0));
        assert_eq!(range_length(&host), RANGE_4);
        // Not a range length: nothing changes, and nothing fails.
        for bad in [&3u32.to_le_bytes()[..], &0u32.to_le_bytes(), &[1, 2, 3], &[]] {
            assert_eq!(index.index(&mut host, MERKLE, RANGE_KEY, Some(bad), 5, T), None);
            assert_eq!(range_length(&host), RANGE_4);
        }
        // A new length gives up the range that was growing.
        assert_eq!(host.table(RANGE), 1);
        index.index(&mut host, MERKLE, RANGE_KEY, Some(&8u32.to_le_bytes()), 5, T);
        assert_eq!((range_length(&host), host.table(RANGE)), (8, 0));
    }

    #[test]
    fn each_insert_drops_two_expired_events_and_every_row_of_them() {
        let (mut index, mut host) = host();
        run(&mut index, &mut host, 1, 2, |_| 3);
        let all = |host: &Mem| (host.table(0), host.table(1), host.table(2), host.table(HASH), host.table(BLOCK), host.table(RANGE_LEAF));
        assert_eq!(all(&host), (6, 6, 6, 6, 2, 2));
        // 30 days after block 1 and a second short of block 2's: block 1's
        // three have expired, block 2's have not.
        let now = T + 1 + LIFE;
        let before = host.removals;
        index.index(&mut host, ALICE, b"a", Some(b"v"), 100, now);
        // Two events, four rows each: at most seven removals an event.
        assert_eq!(host.removals - before, 8);
        assert_eq!(all(&host), (5, 5, 5, 5, 3, 2));
        assert_eq!((lookup(&host, now, 1, 0), lookup(&host, now, 1, 1), lookup(&host, now, 1, 2)), (Found::Nothing, Found::Nothing, Found::Expired));
        // The block's last event takes the block's count and its root.
        let before = host.removals;
        index.index(&mut host, ALICE, b"b", Some(b"v"), 100, now);
        assert_eq!(host.removals - before, 6);
        assert_eq!((count(&host, 1), range_leaf(&host, 1)), (0, None));
        assert!(range_leaf(&host, 2).is_some());
        assert_eq!(all(&host), (5, 5, 5, 5, 2, 1));
        // Nothing more is due.
        let before = host.removals;
        index.index(&mut host, ALICE, b"c", Some(b"v"), 100, now);
        assert_eq!(host.removals - before, 0);
    }

    #[test]
    fn the_end_of_a_block_takes_its_root_into_the_range_and_a_checkpoint_gets_the_range_root_leaf_last() {
        let (mut index, mut host) = host();
        // Blocks 4 to 8: events in 5 (two) and 7 (one), and one in the
        // checkpoint block 8 itself, which is of the NEXT range.
        let roots = run(&mut index, &mut host, 4, 8, |block| match block { 5 => 2, 7 | 8 => 1, _ => 0 });
        assert_eq!((roots[&4], roots[&6]), ([0u8; 32], [0u8; 32]));
        assert_ne!(roots[&5], [0u8; 32]);

        // The range 4..=7: one leaf a block, zero for a block with no event.
        let range = crate::range::range_root(&[roots[&4], roots[&5], roots[&6], roots[&7]]);
        assert_eq!(range_root(&host, 8), Some(RangeRoot { length: 4, root: range }));
        // THE RANGE-ROOT LEAF IS THE LAST LEAF of the checkpoint block:
        // after the block's own event.
        assert_eq!(count(&host, 8), 2);
        let own = leaf_hash(&Leaf { emitter: ALICE, key: 0u32.to_le_bytes().to_vec(), value: value(800) });
        let leaf = range_root_leaf_hash(8, &range);
        assert_eq!(hashed(&host, 8, 0), Some(Hashed { emitter: ALICE, hash: own }));
        assert_eq!(hashed(&host, 8, 1), Some(Hashed { emitter: MERKLE, hash: leaf }));
        // The root was reported again after it, and is the block's.
        assert_eq!(roots[&8], partition_root(2, crate::root(&[own, leaf])));
        assert_eq!(lookup(&host, T + 8, 8, 1), Found::Kept(range_root_leaf(8, &range)));
        assert_eq!(latest(&host, MERKLE, &8u32.to_le_bytes()), Some((8, 1)));
        // Each block that has a root has its row, for a path in the range.
        assert_eq!((range_leaf(&host, 5), range_leaf(&host, 6), range_leaf(&host, 8)), (Some(roots[&5]), None, Some(roots[&8])));

        // A checkpoint block with no event of its own: the leaf is alone.
        let (mut index, mut host) = super::tests::host();
        let roots = run(&mut index, &mut host, 4, 8, |block| (block == 6) as u32);
        let range = crate::range::range_root(&[[0u8; 32], [0u8; 32], roots[&6], [0u8; 32]]);
        assert_eq!(roots[&8], partition_root(1, range_root_leaf_hash(8, &range)));
        assert_eq!(count(&host, 8), 1);
    }

    #[test]
    fn a_range_with_no_event_gets_no_leaf_and_a_range_root_leaf_alone_makes_no_next_one() {
        let (mut index, mut host) = host();
        let roots = run(&mut index, &mut host, 4, 16, |block| (block == 5) as u32);
        // 4..=7 held an event: 8 has the leaf. 8..=11 held only that
        // leaf: 12 has none. 12..=15 held nothing: 16 has none.
        assert_ne!(roots[&8], [0u8; 32]);
        assert_eq!((roots[&12], roots[&16]), ([0u8; 32], [0u8; 32]));
        assert_eq!((range_root(&host, 12), range_root(&host, 16)), (None, None));
        // Nothing is left growing.
        assert_eq!(host.table(RANGE), 0);
    }

    #[test]
    fn a_block_of_a_range_with_no_event_writes_nothing() {
        let (mut index, mut host) = host();
        let (puts, removals) = (host.puts, host.removals);
        for block in 4..=12u32 {
            let reads = host.reads.get();
            index.end_block(&mut host, block, T + block as i64);
            // The length and the block's count; in a checkpoint block the
            // range that ends there as well.
            assert_eq!(host.reads.get() - reads, if block % 4 == 0 { 3 } else { 2 }, "block {block}");
        }
        assert_eq!((host.puts, host.removals), (puts, removals));
        assert!(host.roots.is_empty());
    }

    #[test]
    fn a_new_instance_in_the_middle_of_a_block_goes_on_from_the_rows() {
        let (mut one, mut a) = host();
        let (mut two, mut b) = host();
        for n in 0..5u32 {
            one.index(&mut a, ALICE, &[n as u8], Some(&value(n)), 8, T);
            // The same events, each in an instance that remembers nothing.
            two = Index::new();
            two.index(&mut b, ALICE, &[n as u8], Some(&value(n)), 8, T);
            assert_eq!(a.root(), b.root(), "after event {n}");
        }
        // A range was ending at 8: make one, then end the block both ways.
        for host in [&mut a, &mut b] {
            host.put(&key1(RANGE, 8), &psio::to_pssz(&Range { flagged: true, tree: Growing::default() }));
        }
        one.end_block(&mut a, 8, T);
        Index::new().end_block(&mut b, 8, T);
        assert_eq!(a.root(), b.root());
        assert_eq!(a.rows, b.rows);
        assert_eq!(count(&a, 8), 6);
    }

    #[test]
    fn rows_that_cannot_be_read_stop_nothing() {
        let (mut index, mut host) = host();
        run(&mut index, &mut host, 4, 6, |_| 2);
        // Every row the handler reads back, made unreadable.
        let keys: Vec<Vec<u8>> = host.rows.keys().cloned().collect();
        for key in keys {
            host.rows.insert(key, vec![0xff]);
        }
        host.rows.insert(vec![2, 1], vec![]); // a queue row too short to be one
        for block in 7..=12u32 {
            index = Index::new();
            index.index(&mut host, ALICE, b"k", Some(b"v"), block, T + LIFE + block as i64);
            index.index(&mut host, MERKLE, RANGE_KEY, Some(b"zz"), block, T + LIFE + block as i64);
            index.end_block(&mut host, block, T + LIFE + block as i64);
        }
        // The length row was unreadable: the default range is in force.
        assert_eq!(range_length(&host), DEFAULT_RANGE);
    }

    /// 1,000 EVENTS IN A BLOCK, timed as a whole on the host: the largest
    /// block the cannot-fail thread takes, into an index that already
    /// holds 30 days of older events of which two are dropped an insert;
    /// and the dearest single append (the one that closes the most
    /// subtrees). Run with
    ///
    ///     CARGO_PROFILE_RELEASE_OPT_LEVEL=3 cargo test --release \
    ///         --target "$(rustc -vV | sed -n 's/host: //p')" -p merkle-core \
    ///         a_block_of_1000_events -- --ignored --nocapture
    #[test]
    #[ignore]
    fn a_block_of_1000_events() {
        use std::time::Instant;
        for (name, size) in [("relay's record, 129 bytes", 129usize), ("the largest value, 1,024 bytes", 1024)] {
            for expired in [false, true] {
                let mut least = (u128::MAX, u128::MAX, u128::MAX);
                for round in 0..9u32 {
                    let (mut index, mut host) = (Index::new(), Mem::default());
                    // What the index holds before: 2,000 events of two
                    // earlier blocks, expired or not when the block comes.
                    run(&mut index, &mut host, 1, 2, |_| 1000);
                    let block = 1000 + round;
                    let time = if expired { T + LIFE + 10 } else { T + 10 };
                    let body = vec![7u8; size];
                    let keys: Vec<[u8; 41]> = (0..1024u32).map(|n| { let mut k = [9u8; 41]; k[..4].copy_from_slice(&n.to_le_bytes()); k }).collect();
                    host.roots.clear();
                    let begun = Instant::now();
                    let mut dearest = 0u128;
                    for n in 0..1000usize {
                        let each = Instant::now();
                        index.index(&mut host, ALICE, &keys[n], Some(&body), block, time);
                        dearest = dearest.max(each.elapsed().as_nanos());
                    }
                    let events = begun.elapsed().as_nanos();
                    let ending = Instant::now();
                    index.end_block(&mut host, block, time);
                    let end = ending.elapsed().as_nanos();
                    assert_eq!((host.roots.len(), count(&host, block)), (1000, 1000));
                    least = (least.0.min(events), least.1.min(dearest), least.2.min(end));
                }
                println!(
                    "{name}, {}: 1,000 events {:.2} ms ({} ns an event); the dearest single event {} ns; the end of the block {} ns",
                    if expired { "two expired events dropped an insert" } else { "nothing expired" },
                    least.0 as f64 / 1e6,
                    least.0 / 1000,
                    least.1,
                    least.2
                );
            }
        }
        // THE WORST APPEND: the 512th leaf closes nine subtrees (and the
        // root after it is that one subtree); the root after the 1,000th
        // joins six.
        let (mut index, mut host) = (Index::new(), Mem::default());
        let body = vec![7u8; 129];
        let mut at = BTreeMap::new();
        for n in 0..1000u32 {
            let each = Instant::now();
            index.index(&mut host, ALICE, &n.to_le_bytes(), Some(&body), 50, T);
            at.insert(n + 1, each.elapsed().as_nanos());
        }
        println!("one run, by place: the 1st {} ns, the 512th {} ns, the 1,000th {} ns, the dearest of the 1,000 {} ns", at[&1], at[&512], at[&1000], at.values().max().unwrap());
    }
}
