#![allow(dead_code)]
//! A scratch directory per test, removed when the test ends, and a small
//! deterministic generator.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT: AtomicU32 = AtomicU32::new(0);

pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Scratch {
        let path = std::env::temp_dir().join(format!(
            "psinode-storage-test-{}-{}-{}",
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
    /// A key from a small space with shared prefixes, empty keys and 0xff
    /// bytes, so that seeks land on, before and after keys often.
    pub fn key(&mut self) -> Vec<u8> {
        let alphabet = [0u8, 1, b'a', 0xfe, 0xff];
        let len = self.below(5) as usize;
        (0..len)
            .map(|_| alphabet[self.below(alphabet.len() as u64) as usize])
            .collect()
    }
    pub fn value(&mut self) -> Vec<u8> {
        let len = match self.below(20) {
            0 => 0,
            1 => 300 + self.below(4000) as usize,
            _ => 1 + self.below(24) as usize,
        };
        let seed = self.next();
        (0..len)
            .map(|i| (seed >> ((i % 8) * 8)) as u8 ^ i as u8)
            .collect()
    }
}

/// The rows of a state dump or snapshot file (`db u32, key size u32, key,
/// value size u32, value`, little-endian, after an 8-byte header), up to the
/// footer if there is one.
pub fn read_rows(path: &Path) -> Vec<(u32, Vec<u8>, Vec<u8>)> {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(
        &bytes[..4],
        &0x7388_cf00u32.to_le_bytes(),
        "{}: not a row file",
        path.display()
    );
    let mut rows = Vec::new();
    let mut at = 8;
    let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    while at < bytes.len() {
        let db = u32_at(at);
        if db == u32::MAX {
            break;
        }
        let key_size = u32_at(at + 4) as usize;
        let key = bytes[at + 8..at + 8 + key_size].to_vec();
        at += 8 + key_size;
        let value_size = u32_at(at) as usize;
        let value = bytes[at + 4..at + 4 + value_size].to_vec();
        at += 4 + value_size;
        rows.push((db, key, value));
    }
    rows
}

/// A copy of a directory tree.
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
