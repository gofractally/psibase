//! WHAT ONE MERKLE EVENT COSTS, measured on the host with no chain: the
//! figures a cap on merkle events a transaction and a block is set from.
//!
//!     cd packages/user
//!     CARGO_PROFILE_RELEASE_OPT_LEVEL=3 cargo run --release --target "$(rustc -vV | sed -n 's/host: //p')" -p merkle-core --example bench
//!
//! (The workspace's release profile is for wasm: optimized for size. The
//! variable above makes this run optimized for speed, as a node's own
//! code is. Without it the figures are those of the size profile.)
//!
//! It prints, for a block that already holds n merkle events (n = 0, 100,
//! 1,000, 10,000), the cost of handling ONE more:
//!
//! - the leaf hash (`merkle_core::leaf_hash`), for relay's record (a key
//!   of 41 bytes, a value of 129) and for a value of 1,024 bytes;
//! - the append to the block's tree (`psibase::Merkle::push_impl`): the
//!   inner hashes it makes and its time, at exactly n, on average over
//!   the next 128, and at the worst place near n;
//! - the block's root from the tree as it stands (`Merkle::root`), which
//!   is what the end of a block costs;
//! - the index's insert as `merkle_core::index` models it, over an
//!   ordered store in memory, when nothing has expired and when two
//!   events have and are dropped;
//! - the path of one event among n (`merkle_core::path`): a query's work;
//!
//! and for the end of a block the range tree's step
//! (`merkle_core::range::Growing`): a block with a non-zero root, and a
//! checkpoint block (range 128) with its range root and that root's leaf.
//!
//! Each figure is the least and the middle of ROUNDS rounds, a round
//! being the mean of many repetitions. SHA-256 calls are counted from
//! the structure for the block's tree and its paths (a push makes as
//! many inner hashes as the stack loses entries); for the range tree's
//! steps they are the time divided by the time of one inner hash.

use merkle_core::index::{self, Store};
use merkle_core::range::{range_root_leaf_hash, Growing, DEFAULT_RANGE};
use merkle_core::{leaf_hash, path, root, Leaf};
use psibase::{AccountNumber, Checksum256, Merkle};
use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::Instant;

const ROUNDS: usize = 9;
const SIZES: [usize; 4] = [0, 100, 1_000, 10_000];

#[derive(Default, Clone)]
struct Mem(BTreeMap<Vec<u8>, Vec<u8>>);
impl Store for Mem {
    fn get(&self, key: &[u8]) -> Option<Vec<u8>> {
        self.0.get(key).cloned()
    }
    fn put(&mut self, key: &[u8], value: &[u8]) {
        self.0.insert(key.to_vec(), value.to_vec());
    }
    fn remove(&mut self, key: &[u8]) {
        self.0.remove(key);
    }
    fn first_from(&self, key: &[u8], prefix: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        self.0.range(key.to_vec()..).next().filter(|(k, _)| k.starts_with(prefix)).map(|(k, v)| (k.clone(), v.clone()))
    }
    fn last_under(&self, prefix: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        let mut end = prefix.to_vec();
        end.push(0xff);
        self.0.range(prefix.to_vec()..end).next_back().map(|(k, v)| (k.clone(), v.clone()))
    }
}

fn relay() -> AccountNumber {
    AccountNumber::new(psibase::account_raw!("relay"))
}

/// A leaf as relay emits one: a key of 41 bytes, a value of `value` bytes.
fn leaf(number: u64, value: usize) -> Leaf {
    let mut key = vec![40u8; 41];
    key[33..].copy_from_slice(&number.to_le_bytes());
    let mut bytes = vec![7u8; value];
    bytes[..8].copy_from_slice(&number.to_le_bytes());
    Leaf { emitter: relay(), key, value: bytes }
}

fn hash_of(number: u64) -> Checksum256 {
    psibase::sha256(&number.to_le_bytes())
}

/// Nanoseconds a repetition: the least and the middle of the rounds.
fn timed(mut round: impl FnMut() -> f64) -> (f64, f64) {
    let mut all: Vec<f64> = (0..ROUNDS).map(|_| round()).collect();
    all.sort_by(|a, b| a.partial_cmp(b).unwrap());
    (all[0], all[all.len() / 2])
}

fn mean_ns(reps: usize, mut once: impl FnMut(usize)) -> f64 {
    let started = Instant::now();
    for rep in 0..reps {
        once(rep);
    }
    started.elapsed().as_nanos() as f64 / reps as f64
}

fn show(what: &str, n: usize, (least, middle): (f64, f64), hashes: &str) {
    println!("| {what} | {n} | {least:.0} | {middle:.0} | {hashes} |");
}

fn tree_of(n: usize) -> Merkle {
    let mut tree = Merkle::default();
    (0..n as u64).for_each(|i| tree.push_impl(hash_of(i)));
    tree
}

fn main() {
    println!("ONE MERKLE EVENT, on the host. Times in nanoseconds: the least and the middle of {ROUNDS} rounds.");
    println!();
    println!("| What | n: events the block already holds | least ns | middle ns | SHA-256 calls |");
    println!("|---|---|---|---|---|");

    // ONE INNER HASH, for reference: sha256 of 65 bytes.
    let (a, b) = (hash_of(1), hash_of(2));
    let combine = timed(|| mean_ns(20_000, |_| {
        black_box(Merkle::combine(black_box(&a), black_box(&b)));
    }));
    show("one inner hash (two hashes joined)", 0, combine, "1");

    // (a) THE LEAF HASH. It does not depend on n.
    for (name, value) in [("leaf hash, value 129 bytes (relay's record), key 41", 129), ("leaf hash, value 1,024 bytes, key 41", 1024)] {
        let one = leaf(1, value);
        let cost = timed(|| mean_ns(20_000, |_| {
            black_box(leaf_hash(black_box(&one)));
        }));
        show(name, 0, cost, "1 (over the packed leaf)");
    }

    for n in SIZES {
        let tree = tree_of(n);
        // (b) THE APPEND, at exactly n.
        let made = |tree: &Merkle| {
            let mut next = tree.clone();
            next.push_impl(hash_of(u64::MAX));
            tree.stack.len() + 1 - next.stack.len()
        };
        // (The leaf's hash is made beforehand: it is counted above.)
        let fresh = hash_of(9);
        let at_n = timed(|| mean_ns(5_000, |_| {
            let mut next = tree.clone();
            next.push_impl(black_box(fresh));
            black_box(next);
        }));
        let baseline = timed(|| mean_ns(5_000, |_| {
            let next = tree.clone();
            black_box(fresh);
            black_box(next);
        }));
        show("append to the block's tree, at exactly n (less the copy of the tree the measurement makes)", n, ((at_n.0 - baseline.0).max(0.0), (at_n.1 - baseline.1).max(0.0)), &format!("{}", made(&tree)));
        // On average over the next 128 appends.
        let mut inner = 0usize;
        let mut walk = tree.clone();
        for i in 0..128u64 {
            let before = walk.stack.len();
            walk.push_impl(hash_of(i));
            inner += before + 1 - walk.stack.len();
        }
        let run = timed(|| {
            let mut walk = tree.clone();
            let hashes: Vec<Checksum256> = (0..128u64).map(hash_of).collect();
            mean_ns(128, |i| walk.push_impl(hashes[i]))
        });
        show("append to the block's tree, the mean of the next 128", n, run, &format!("{:.2} a append", inner as f64 / 128.0));
        // The worst place near n: just before a power of two.
        let worst_at = (n.max(1)).next_power_of_two() - 1;
        let worst_tree = tree_of(worst_at);
        let worst = timed(|| mean_ns(5_000, |_| {
            let mut next = worst_tree.clone();
            next.push_impl(black_box(fresh));
            black_box(next);
        }));
        let worst_base = timed(|| mean_ns(5_000, |_| {
            let next = worst_tree.clone();
            black_box(fresh);
            black_box(next);
        }));
        show(
            &format!("append at the worst place near n (the block holds {worst_at}; less the copy)"),
            n,
            ((worst.0 - worst_base.0).max(0.0), (worst.1 - worst_base.1).max(0.0)),
            &format!("{}", made(&worst_tree)),
        );
        // THE BLOCK'S ROOT from the tree as it stands: the end of a block.
        show("the block's root from its tree (the end of a block)", n, timed(|| mean_ns(5_000, |_| {
            black_box(black_box(&tree).root());
        })), &format!("{}", tree.stack.len().saturating_sub(1)));

        // (c), (d) THE INDEX'S INSERT, over a store that holds n events.
        let filled = |expires: i64| {
            let mut store = Mem::default();
            for i in 0..n as u64 {
                index::insert(&mut store, 0, 7, i as u32, &leaf(i, 129), expires);
            }
            store
        };
        for (name, expires, now) in [("index insert, nothing expired", 1_000_000i64, 10i64), ("index insert that first drops two expired events", 5, 10)] {
            let base = filled(expires);
            let reps = 200;
            let leaves: Vec<Leaf> = (0..reps as u64).map(|i| leaf(1_000_000 + i, 129)).collect();
            let cost = timed(|| {
                let mut store = base.clone();
                mean_ns(reps, |i| {
                    black_box(index::insert(&mut store, now, 8, i as u32, &leaves[i], 2_000_000));
                })
            });
            show(name, n, cost, "0");
        }

        // A QUERY'S WORK: the path of one event among the block's.
        let count = n.max(1);
        let hashes: Vec<Checksum256> = (0..count as u64).map(hash_of).collect();
        let at = count / 2;
        let length = path(&hashes, at).unwrap().len();
        let reps = if count >= 10_000 { 20 } else { 500 };
        show(&format!("path of one event among {count} (a query)"), n, timed(|| mean_ns(reps, |_| {
            black_box(path(black_box(&hashes), at));
        })), &format!("{}", count - 1 - length));
        show(&format!("root of {count} leaf hashes from nothing (what a query checks against)"), n, timed(|| mean_ns(reps, |_| {
            black_box(root(black_box(&hashes)));
        })), &format!("{}", count - 1));
    }

    // THE END OF A BLOCK: the range tree.
    println!();
    println!("THE RANGE TREE'S STEP at the end of a block (range {DEFAULT_RANGE}). SHA-256 calls here are the time divided by one inner hash.");
    println!();
    println!("| What | least ns | middle ns | SHA-256 calls, about |");
    println!("|---|---|---|---|");
    let about = |ns: f64| format!("{:.1}", ns / combine.1);
    // Every block of the range has a non-zero root: one push a block.
    let every = timed(|| {
        let mut tree = Growing::default();
        let roots: Vec<Checksum256> = (0..DEFAULT_RANGE as u64).map(hash_of).collect();
        mean_ns(DEFAULT_RANGE as usize, |i| tree.push(roots[i]))
    });
    println!("| a block with a non-zero root, every block of the range having one (the mean over the range) | {:.0} | {:.0} | {} |", every.0, every.1, about(every.1));
    // Only this block has one, after 126 empty ones: the padding is made here.
    let one_root = hash_of(3);
    let lone = timed(|| mean_ns(2_000, |_| {
        let mut tree = Growing::default();
        tree.pad_to(DEFAULT_RANGE - 2);
        tree.push(black_box(one_root));
        black_box(tree);
    }));
    println!("| a block with a non-zero root after 126 blocks with none (their places are filled in this step) | {:.0} | {:.0} | {} |", lone.0, lone.1, about(lone.1));
    // The checkpoint block: the range root and its leaf.
    let full: Growing = {
        let mut tree = Growing::default();
        (0..DEFAULT_RANGE as u64).for_each(|i| tree.push(hash_of(i)));
        tree
    };
    let checkpoint = timed(|| mean_ns(5_000, |_| {
        let mut ended = black_box(&full).clone();
        ended.pad_to(DEFAULT_RANGE);
        let root = ended.root();
        black_box(range_root_leaf_hash(black_box(1280), &root));
    }));
    println!("| a checkpoint block after a full range: the range root and the hash of its leaf | {:.0} | {:.0} | {} |", checkpoint.0, checkpoint.1, about(checkpoint.1));
    let sparse = timed(|| mean_ns(2_000, |_| {
        let mut ended = Growing::default();
        ended.push(black_box(one_root));
        ended.pad_to(DEFAULT_RANGE);
        let root = ended.root();
        black_box(range_root_leaf_hash(black_box(1280), &root));
    }));
    println!("| a checkpoint block after a range with one event in its first block: the padding, the range root and its leaf | {:.0} | {:.0} | {} |", sparse.0, sparse.1, about(sparse.1));

    // WHAT THE BLOCK'S TREE HOLDS.
    println!();
    for n in SIZES {
        let tree = tree_of(n);
        println!(
            "The block's tree at {n} events: {} hashes held ({} bytes with its count); the leaf hashes a path is later made from are kept beside it, one a event: {} bytes.",
            tree.stack.len(),
            tree.stack.len() * 32 + 8,
            n * 32
        );
    }
}
