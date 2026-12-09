#![allow(dead_code)]
//! Shared by the tests: a scratch directory, a generator, and "every read"
//! of one database compared with a map.

use psibase::DbId;
use psinode_native::db::{Database, KvResult};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

pub type Map = BTreeMap<Vec<u8>, Vec<u8>>;

static NEXT: AtomicU32 = AtomicU32::new(0);

pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Scratch {
        let path = std::env::temp_dir().join(format!(
            "psinode-native-test-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            name
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Scratch(path)
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
    pub fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            copy_tree(&entry.path(), &target);
        } else if kind.is_file() {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// splitmix64
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    pub fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
    /// A key from a small space with shared prefixes, the empty key and 0xff
    /// bytes, so that seeks land on, before and after keys often.
    pub fn key(&mut self) -> Vec<u8> {
        let alphabet = [0u8, 1, b'a', 0xfe, 0xff];
        let len = self.below(5) as usize;
        (0..len)
            .map(|_| alphabet[self.below(alphabet.len() as u64) as usize])
            .collect()
    }
    pub fn value(&mut self) -> Vec<u8> {
        let len = match self.below(40) {
            0 => 0,
            1 => 300 + self.below(3000) as usize,
            _ => 1 + self.below(20) as usize,
        };
        let seed = self.next();
        (0..len)
            .map(|i| (seed >> ((i % 8) * 8)) as u8 ^ i as u8)
            .collect()
    }
}

pub fn pair(found: Option<(&Vec<u8>, &Vec<u8>)>) -> Option<KvResult> {
    found.map(|(k, v)| KvResult {
        key: k.clone(),
        value: v.clone(),
    })
}

/// What `kvGreaterEqualRaw(key, match)` is of a map.
pub fn model_ge(m: &Map, key: &[u8], match_size: usize) -> Option<KvResult> {
    pair(m.range(key.to_vec()..).next())
        .filter(|r| r.key.len() >= match_size && r.key[..match_size] == key[..match_size])
}
/// What `kvLessThanRaw(key, match)` is of a map.
pub fn model_lt(m: &Map, key: &[u8], match_size: usize) -> Option<KvResult> {
    pair(m.range(..key.to_vec()).next_back())
        .filter(|r| r.key.len() >= match_size && r.key[..match_size] == key[..match_size])
}
/// What `kvMaxRaw(prefix)` is of a map.
pub fn model_max(m: &Map, prefix: &[u8]) -> Option<KvResult> {
    pair(m.iter().rev().find(|(k, _)| k.starts_with(prefix)))
}

/// The four reads at one key, against the map. Returns how many reads.
pub fn check_at(
    db: &Database,
    id: DbId,
    model: &Map,
    key: &[u8],
    match_size: usize,
    what: &str,
) -> u64 {
    let m = match_size.min(key.len());
    assert_eq!(
        db.kv_get_raw(id, key).unwrap(),
        model.get(key).cloned(),
        "{what}: get {id:?} {key:x?}"
    );
    assert_eq!(
        db.kv_contains(id, key).unwrap(),
        model.contains_key(key),
        "{what}: contains {id:?} {key:x?}"
    );
    assert_eq!(
        db.kv_greater_equal_raw(id, key, m).unwrap(),
        model_ge(model, key, m),
        "{what}: greater-equal {id:?} {key:x?} match {m}"
    );
    assert_eq!(
        db.kv_less_than_raw(id, key, m).unwrap(),
        model_lt(model, key, m),
        "{what}: less-than {id:?} {key:x?} match {m}"
    );
    assert_eq!(
        db.kv_max_raw(id, key).unwrap(),
        model_max(model, key),
        "{what}: max {id:?} {key:x?}"
    );
    5
}

/// The database in key order, read the way `BuildStateChecksum::hash` and
/// every scan of the node read it: `kvGreaterEqualRaw(last key ‖ 00, 0)`.
pub fn scan(db: &Database, id: DbId) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut rows = Vec::new();
    let mut key = Vec::new();
    while let Some(found) = db.kv_greater_equal_raw(id, &key, 0).unwrap() {
        key.clone_from(&found.key);
        key.push(0);
        rows.push((found.key, found.value));
    }
    rows
}

/// Forward and backward iteration equal to the map. Returns how many reads.
pub fn check_scan(db: &Database, id: DbId, model: &Map, what: &str) -> u64 {
    let forward = scan(db, id);
    assert_eq!(forward.len(), model.len(), "{what}: {id:?} row count");
    assert!(
        forward.iter().map(|(k, v)| (k, v)).eq(model.iter()),
        "{what}: {id:?} forward iteration differs"
    );
    let mut backward = Vec::new();
    let mut at = db.kv_max_raw(id, &[]).unwrap();
    while let Some(found) = at {
        at = db.kv_less_than_raw(id, &found.key, 0).unwrap();
        backward.push((found.key, found.value));
    }
    backward.reverse();
    assert!(
        backward == forward,
        "{what}: {id:?} backward iteration differs"
    );
    2 * model.len() as u64 + 2
}

/// Every read operation over every row: point reads, both iterations, seeks
/// at and around each key with and without a required prefix, and the
/// maximum of every prefix of the lengths the node uses. Returns how many
/// reads were compared.
pub fn check_everything(db: &Database, id: DbId, model: &Map, what: &str) -> u64 {
    let mut reads = check_scan(db, id, model, what);
    let mut prefixes: std::collections::BTreeSet<Vec<u8>> = Default::default();
    prefixes.insert(Vec::new());
    for key in model.keys() {
        for match_size in [0, 1, 3, key.len()] {
            reads += check_at(db, id, model, key, match_size, what);
        }
        // just after, and just before the next key with another last byte
        let mut after = key.clone();
        after.push(0);
        reads += check_at(db, id, model, &after, key.len(), what);
        if let Some(last) = after.iter_mut().rev().nth(1) {
            if *last != 0xff {
                *last += 1;
                after.pop();
                reads += check_at(db, id, model, &after, after.len() - 1, what);
            }
        }
        for len in [1, 2, 3, 4, 8, 11, 35] {
            if len <= key.len() {
                prefixes.insert(key[..len].to_vec());
            }
        }
    }
    for prefix in &prefixes {
        assert_eq!(
            db.kv_max_raw(id, prefix).unwrap(),
            model_max(model, prefix),
            "{what}: max {id:?} {prefix:x?}"
        );
        assert_eq!(
            db.kv_greater_equal_raw(id, prefix, prefix.len()).unwrap(),
            model_ge(model, prefix, prefix.len()),
            "{what}: first of prefix {id:?} {prefix:x?}"
        );
        reads += 2;
    }
    reads
}
pub mod index_services;
