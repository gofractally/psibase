//! The database handles of a service (`BucketSet.hpp`, `BucketSet.cpp`),
//! and the handle and resource types of common `db.hpp` that the Rust
//! `psibase` crate does not have.
//!
//! Handle numbers are returned to wasm, so the order in which slots are
//! reused is objective (plan 2.6, "Handle allocation").

use crate::db::KvResult;
use crate::error::{check, Result};
use psibase::{AccountNumber, DbId};

/// C++ `KvMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum KvMode {
    None = 0,
    Read = 1,
    Write = 2,
    ReadWrite = 3,
}

impl KvMode {
    /// C++ `static_cast<KvMode>(mode)` for a number a service passed. A
    /// number that names no mode cannot be compared with one, so it is kept
    /// apart; callers have checked it where the C++ has.
    pub fn from_u32(mode: u32) -> Option<KvMode> {
        Some(match mode {
            0 => KvMode::None,
            1 => KvMode::Read,
            2 => KvMode::Write,
            3 => KvMode::ReadWrite,
            _ => return None,
        })
    }
}

/// C++ `KvHandle`: an index into the calling service's table.
pub type KvHandle = u32;

/// C++ `CallFlags`.
pub mod call_flags {
    pub const NONE: u64 = 0;
    pub const RUN_MODE_RPC: u64 = 1;
    pub const RUN_MODE_CALLBACK: u64 = 2;
}

/// C++ `KvResourceKey`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, psio::PsszPack, psio::PsszUnpack)]
pub struct KvResourceKey {
    pub service: AccountNumber,
    pub db: u32,
}

/// C++ `KvResourceDelta`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
#[allow(non_snake_case)]
pub struct KvResourceDelta {
    pub records: i64,
    pub keyBytes: i64,
    pub valueBytes: i64,
}

/// C++ `KvResourcePair`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct KvResourcePair {
    pub first: KvResourceKey,
    pub second: KvResourceDelta,
}

/// C++ `KvResourceMap`: sorted by key (`getDelta`).
pub type KvResourceMap = Vec<KvResourcePair>;

/// C++ `Bucket`: one open handle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bucket {
    pub db: DbId,
    pub prefix: Vec<u8>,
    pub mode: KvMode,
}

impl Bucket {
    /// C++ `explicit operator bool`.
    pub fn is_open(&self) -> bool {
        self.mode != KvMode::None
    }
    /// The handle's prefix followed by `subkey`.
    pub fn key(&self, subkey: &[u8]) -> Vec<u8> {
        let mut result = Vec::with_capacity(subkey.len() + self.prefix.len());
        result.extend_from_slice(&self.prefix);
        result.extend_from_slice(subkey);
        result
    }
    /// Removes the handle's prefix from the key of a result.
    pub fn trim_result(&self, result: Option<KvResult>) -> Option<KvResult> {
        result.map(|mut r| {
            r.key.drain(..self.prefix.len());
            r
        })
    }
    pub fn is_read(&self) -> bool {
        self.mode == KvMode::Read || self.mode == KvMode::ReadWrite
    }
    pub fn is_write(&self) -> bool {
        self.mode == KvMode::Write || self.mode == KvMode::ReadWrite
    }
}

/// C++ `Bucket::to_string`; `psio::to_hex` is upper case.
impl std::fmt::Display for Bucket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "db={} prefix=", self.db as u32)?;
        for byte in &self.prefix {
            write!(f, "{byte:02X}")?;
        }
        write!(f, " mode={}", self.mode as u32)
    }
}

/// C++ `BucketSet`.
#[derive(Clone, Debug, Default)]
pub struct BucketSet {
    pub buckets: Vec<Bucket>,
}

impl BucketSet {
    /// Reuses the lowest-numbered free slot, otherwise appends.
    pub fn open(&mut self, db: DbId, prefix: Vec<u8>, mode: KvMode, limit: u32) -> Result<KvHandle> {
        check(mode != KvMode::None, "Invalid mode")?;
        for (index, bucket) in self.buckets.iter_mut().enumerate() {
            if !bucket.is_open() {
                *bucket = Bucket { db, prefix, mode };
                return Ok(index as KvHandle);
            }
        }
        check((self.buckets.len() as u64) < u64::from(limit), "Too many database handles")?;
        self.buckets.push(Bucket { db, prefix, mode });
        Ok((self.buckets.len() - 1) as KvHandle)
    }

    /// Imports `src`: free slots in ascending order, then appended; fails
    /// if what is left to append does not fit. `src` is left empty, also
    /// when this fails after some were placed (the C++ moves from them and
    /// does not clear on a throw; nothing reads them again either way,
    /// because the failure ends the transaction).
    pub fn add(&mut self, src: &mut Vec<Bucket>, limit: u32) -> Result<Vec<KvHandle>> {
        let mut result = Vec::new();
        let source = std::mem::take(src);
        let mut src_iter = source.into_iter().peekable();
        let mut dest = 0usize;
        while src_iter.peek().is_some() {
            while dest != self.buckets.len() && self.buckets[dest].is_open() {
                dest += 1;
            }
            if dest == self.buckets.len() {
                // C++: srcEnd - srcIter <= limit - buckets.size(), the right
                // side in unsigned arithmetic (a table never exceeds limit).
                let remaining = src_iter.len() as u64;
                let room = u64::from(limit).wrapping_sub(self.buckets.len() as u64);
                check(remaining <= room, "Too many database handles")?;
                for bucket in src_iter {
                    result.push(self.buckets.len() as KvHandle);
                    self.buckets.push(bucket);
                }
                break;
            }
            self.buckets[dest] = src_iter.next().expect("peeked");
            result.push(dest as KvHandle);
            dest += 1;
        }
        Ok(result)
    }

    /// Marks the slot free; its number is reused, its contents stay.
    pub fn close(&mut self, handle: KvHandle) -> Result<()> {
        let index = handle as usize;
        check(
            index < self.buckets.len() && self.buckets[index].mode != KvMode::None,
            "Invalid bucket",
        )?;
        self.buckets[index].mode = KvMode::None;
        Ok(())
    }

    /// C++ `operator[]`.
    pub fn get(&self, handle: KvHandle) -> Result<&Bucket> {
        let index = handle as usize;
        check(
            index < self.buckets.len() && self.buckets[index].mode != KvMode::None,
            "Invalid bucket",
        )?;
        Ok(&self.buckets[index])
    }
}
