//! The Merkle root of a key-value database (C++ `psibase/KvMerkle.hpp`,
//! `common/src/KvMerkle.cpp`).
//!
//! The leaf for a key-value pair is
//! `sha256(00 || key length (u32 LE) || key || value length (u32 LE) || value)`.
//! An inner node is `sha256(01 || lhs || rhs)`.
//!
//! Subtrees are combined in pairs based on key. There are two kinds of nodes:
//! - The node for the subtree `(b0, b1, ..., bn, 0)` is combined with the node
//!   for the subtree `(b0, b1, ..., bn, 1)` if both exist.
//! - The leaf node for a key is combined with the node for all other keys
//!   that have it as a prefix if both exist.
//!
//! The empty database is the zero hash. Keys are pushed in increasing order.
//! `push_hash` and `pop_n` are the C++ functions line for line: the stack
//! discipline is the definition.

use crate::{sha256, Checksum256, Merkle};

const ZERO: Checksum256 = Checksum256([0u8; 32]);

/// Keys were not pushed in strictly increasing order (C++ `check(...,
/// "Keys must be inserted in increasing order")`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KvMerkleOrderError;

impl std::fmt::Display for KvMerkleOrderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Keys must be inserted in increasing order")
    }
}
impl std::error::Error for KvMerkleOrderError {}

fn common_prefix_bits_byte(lhs: u8, rhs: u8) -> usize {
    let x = lhs ^ rhs;
    if x == 0 {
        8
    } else {
        x.leading_zeros() as usize
    }
}

fn common_prefix_bits(lhs: &[u8], rhs: &[u8]) -> Result<usize, KvMerkleOrderError> {
    let len = lhs.len().min(rhs.len());
    for i in 0..len {
        if lhs[i] != rhs[i] {
            if lhs[i] >= rhs[i] {
                return Err(KvMerkleOrderError);
            }
            return Ok(i * 8 + common_prefix_bits_byte(lhs[i], rhs[i]));
        }
    }
    if len >= rhs.len() {
        return Err(KvMerkleOrderError);
    }
    Ok(len * 8)
}

fn get_stack_after(key: &[u8], n: usize) -> usize {
    let mut i = n / 8;
    if i == key.len() {
        return 0;
    }
    let mut result = 1 + (key[i] & (0xffu8 >> (n % 8))).count_ones() as usize;
    i += 1;
    while i != key.len() {
        result += 1 + key[i].count_ones() as usize;
        i += 1;
    }
    result
}

fn get_stack_size(key: &[u8]) -> usize {
    1 + key.len() + key.iter().map(|b| b.count_ones() as usize).sum::<usize>()
}

/// The hash of the leaf for a key-value pair (C++ `KvMerkle::Item::get_hash`).
pub fn kv_leaf_hash(key: &[u8], value: &[u8]) -> Checksum256 {
    let mut data = Vec::with_capacity(9 + key.len() + value.len());
    data.push(0u8);
    data.extend_from_slice(&(key.len() as u32).to_le_bytes());
    data.extend_from_slice(key);
    data.extend_from_slice(&(value.len() as u32).to_le_bytes());
    data.extend_from_slice(value);
    sha256(&data)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KvMerkle {
    // The stack contains:
    // - for i in 0..current_key.len()
    //   - leaf at current_key[..i]
    //   - previous subtrees for each non-zero bit of current_key[i]
    // - leaf at current_key
    //
    // An empty stack is a special case which represents the initial state.
    pub stack: Vec<Checksum256>,
    pub current_key: Vec<u8>,
}

impl KvMerkle {
    pub fn new() -> Self {
        Self::default()
    }

    /// The root of everything pushed. Leaves the tree empty, as the C++
    /// rvalue-qualified `root()` does.
    pub fn root(&mut self) -> Checksum256 {
        if self.stack.is_empty() {
            return ZERO;
        }
        self.pop_n(self.stack.len() - 1);
        let result = *self.stack.last().unwrap();
        self.stack.clear();
        self.current_key.clear();
        result
    }

    pub fn push(&mut self, key: &[u8], value: &[u8]) -> Result<(), KvMerkleOrderError> {
        self.push_hash(key, kv_leaf_hash(key, value))
    }

    pub fn push_hash(&mut self, key: &[u8], value: Checksum256) -> Result<(), KvMerkleOrderError> {
        if self.stack.is_empty() {
            if key.is_empty() {
                self.stack.push(value);
                return Ok(());
            } else {
                self.stack.push(ZERO);
            }
        }
        let n = common_prefix_bits(&self.current_key, key)?;
        let bits_to_remove = get_stack_after(&self.current_key, n);
        let bits_to_add = get_stack_after(key, n);
        let new_stack_size = self.stack.len() - bits_to_remove + bits_to_add;
        if bits_to_remove != 0 {
            self.pop_n(bits_to_remove - 1);
        }
        debug_assert!(self.stack.len() < new_stack_size);
        self.stack.resize(new_stack_size, ZERO);
        *self.stack.last_mut().unwrap() = value;
        // make current_key = key
        let bytes_kept = n / 8;
        self.current_key.truncate(bytes_kept);
        self.current_key.extend_from_slice(&key[bytes_kept..]);
        // sanity check
        debug_assert_eq!(get_stack_size(&self.current_key), self.stack.len());
        Ok(())
    }

    /// An absent side (the zero hash) is skipped.
    pub fn combine(lhs: &Checksum256, rhs: &Checksum256) -> Checksum256 {
        if *lhs == ZERO {
            return *rhs;
        }
        if *rhs == ZERO {
            return *lhs;
        }
        Merkle::combine(lhs, rhs)
    }

    fn pop_n(&mut self, n: usize) {
        let mut top = self.stack.pop().unwrap();
        for _ in 0..n {
            let node = self.stack.pop().unwrap();
            top = Self::combine(&node, &top);
        }
        self.stack.push(top);
    }
}

/// The root of a whole database given in key order.
pub fn kv_merkle_root<'a, I>(rows: I) -> Result<Checksum256, KvMerkleOrderError>
where
    I: IntoIterator<Item = (&'a [u8], &'a [u8])>,
{
    let mut merkle = KvMerkle::new();
    for (key, value) in rows {
        merkle.push(key, value)?;
    }
    Ok(merkle.root())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    type Rows = BTreeMap<Vec<u8>, Vec<u8>>;

    fn bit(key: &[u8], i: usize) -> bool {
        key[i / 8] & (0x80 >> (i % 8)) != 0
    }

    /// The definition, written from the comment at `KvMerkle.hpp:11-21`
    /// with no stack: `rows` are the keys that begin with the first `depth`
    /// bits of `prefix_of`.
    fn naive(rows: &[(&Vec<u8>, &Vec<u8>)], depth: usize) -> Checksum256 {
        if rows.is_empty() {
            return ZERO;
        }
        let mut rest = rows;
        let mut leaf = ZERO;
        // A key ends only at a byte boundary; in key order it comes first.
        if depth % 8 == 0 && rows[0].0.len() * 8 == depth {
            leaf = kv_leaf_hash(rows[0].0, rows[0].1);
            rest = &rows[1..];
        }
        let split = rest.partition_point(|(k, _)| !bit(k, depth));
        let extensions = KvMerkle::combine(
            &naive(&rest[..split], depth + 1),
            &naive(&rest[split..], depth + 1),
        );
        KvMerkle::combine(&leaf, &extensions)
    }

    fn both(rows: &Rows) -> Checksum256 {
        let list: Vec<_> = rows.iter().collect();
        let expected = naive(&list, 0);
        let actual =
            kv_merkle_root(rows.iter().map(|(k, v)| (k.as_slice(), v.as_slice()))).unwrap();
        assert_eq!(
            actual,
            expected,
            "keys {:x?}",
            rows.keys().collect::<Vec<_>>()
        );
        actual
    }

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            // splitmix64
            self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
            z ^ (z >> 31)
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    #[test]
    fn empty_and_single() {
        assert_eq!(both(&Rows::new()), ZERO);
        let mut rows = Rows::new();
        rows.insert(vec![], b"v".to_vec());
        assert_eq!(both(&rows), kv_leaf_hash(b"", b"v"));
        let mut rows = Rows::new();
        rows.insert(b"key".to_vec(), b"value".to_vec());
        assert_eq!(both(&rows), kv_leaf_hash(b"key", b"value"));
        assert_eq!(
            kv_leaf_hash(b"k", b"vv"),
            sha256(&[0, 1, 0, 0, 0, b'k', 2, 0, 0, 0, b'v', b'v'])
        );
    }

    #[test]
    fn two_keys_and_a_prefix() {
        let a = kv_leaf_hash(b"a", b"1");
        let ab = kv_leaf_hash(b"ab", b"2");
        let b = kv_leaf_hash(b"b", b"3");
        let mut rows = Rows::new();
        rows.insert(b"a".to_vec(), b"1".to_vec());
        rows.insert(b"ab".to_vec(), b"2".to_vec());
        assert_eq!(both(&rows), Merkle::combine(&a, &ab));
        rows.insert(b"b".to_vec(), b"3".to_vec());
        assert_eq!(both(&rows), Merkle::combine(&Merkle::combine(&a, &ab), &b));
    }

    #[test]
    fn order_is_required() {
        let mut m = KvMerkle::new();
        m.push(b"b", b"").unwrap();
        assert_eq!(m.push(b"a", b""), Err(KvMerkleOrderError));
        let mut m = KvMerkle::new();
        m.push(b"b", b"").unwrap();
        assert_eq!(m.push(b"b", b""), Err(KvMerkleOrderError));
        let mut m = KvMerkle::new();
        m.push(b"", b"").unwrap();
        assert_eq!(m.push(b"", b""), Err(KvMerkleOrderError));
        let mut m = KvMerkle::new();
        m.push(b"ab", b"").unwrap();
        assert_eq!(m.push(b"a", b""), Err(KvMerkleOrderError));
    }

    #[test]
    fn random_key_sets_match_the_definition() {
        let mut rng = Rng(0x5eed);
        for round in 0..3000 {
            let mut rows = Rows::new();
            let count = rng.below(if round % 10 == 0 { 60 } else { 12 });
            // A small alphabet makes shared prefixes, prefix keys and runs
            // of 0x00 and 0xff common.
            let alphabet: &[u8] = match round % 4 {
                0 => &[0x00, 0xff],
                1 => &[0x00, 0x01, 0x80, 0xff],
                2 => &[0x00, 0x7f, 0x80, 0xfe, 0xff, 0x55, 0xaa],
                _ => &[],
            };
            for _ in 0..count {
                let len = rng.below(6) as usize;
                let key: Vec<u8> = (0..len)
                    .map(|_| {
                        if alphabet.is_empty() {
                            rng.next() as u8
                        } else {
                            alphabet[rng.below(alphabet.len() as u64) as usize]
                        }
                    })
                    .collect();
                let value: Vec<u8> = (0..rng.below(4)).map(|_| rng.next() as u8).collect();
                rows.insert(key, value);
            }
            both(&rows);
        }
    }

    #[test]
    fn every_subset_of_a_small_key_space() {
        // All keys of at most two bytes over {00, 80, ff}: 13 keys, 8192 sets.
        let alphabet = [0x00u8, 0x80, 0xff];
        let mut keys: Vec<Vec<u8>> = vec![vec![]];
        for a in alphabet {
            keys.push(vec![a]);
            for b in alphabet {
                keys.push(vec![a, b]);
            }
        }
        assert_eq!(keys.len(), 13);
        for mask in 0u32..(1 << keys.len()) {
            let mut rows = Rows::new();
            for (i, key) in keys.iter().enumerate() {
                if mask & (1 << i) != 0 {
                    rows.insert(key.clone(), vec![i as u8]);
                }
            }
            both(&rows);
        }
    }
}
