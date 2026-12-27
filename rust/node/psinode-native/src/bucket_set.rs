//! The database handles of a service (`BucketSet.hpp`, `BucketSet.cpp`),
//! and the handle and resource types of common `db.hpp` that the Rust
//! `psibase` crate does not have.
//!
//! Handle numbers are returned to wasm, so the order in which slots are
//! reused is objective (plan 2.6, "Handle allocation").

use crate::db::KvResult;
use crate::error::{check_as, Cause, Result};
use psibase::DbId;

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

/// C++ `CallFlags`: one value, not bits.
pub mod call_flags {
    pub const NONE: u64 = 0;
    pub const RUN_MODE_RPC: u64 = 1;
    pub const RUN_MODE_CALLBACK: u64 = 2;
    /// A service has a claim checked (doc/consensus/claims-build.md, 3.5):
    /// `service` is the id of stored code, as a number, and the node runs
    /// that code as it runs the code a transaction's claim names.
    pub const RUN_MODE_VERIFY: u64 = 3;
}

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

/// How `kvClose` refuses a handle the table started with.
pub const STARTING_HANDLES_STAY: &str = "the handles a service starts with cannot be closed";

/// C++ `BucketSet`.
#[derive(Clone, Debug, Default)]
pub struct BucketSet {
    pub buckets: Vec<Bucket>,
    /// How many handles the table started with
    /// ([`BucketSet::starting_with`]). They have the numbers below this,
    /// and they are never closed, so those numbers are never free.
    started: usize,
}

impl BucketSet {
    /// The table of an instance that starts with `entries` open: they have
    /// the numbers from 0, in their order, for the life of the table
    /// (doc/consensus/host-api.md, "The two handles a service starts
    /// with"). What the entries are is not decided here
    /// (`db_mode::starting_handles`).
    pub fn starting_with(entries: Vec<Bucket>) -> BucketSet {
        BucketSet {
            started: entries.len(),
            buckets: entries,
        }
    }

    /// Reuses the lowest-numbered free slot, otherwise appends.
    pub fn open(
        &mut self,
        db: DbId,
        prefix: Vec<u8>,
        mode: KvMode,
        limit: u32,
    ) -> Result<KvHandle> {
        check_as(mode != KvMode::None, Cause::Argument, "Invalid mode")?;
        for (index, bucket) in self.buckets.iter_mut().enumerate() {
            if !bucket.is_open() {
                *bucket = Bucket { db, prefix, mode };
                return Ok(index as KvHandle);
            }
        }
        check_as(
            (self.buckets.len() as u64) < u64::from(limit),
            Cause::Limit,
            "Too many database handles",
        )?;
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
                check_as(remaining <= room, Cause::Limit, "Too many database handles")?;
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

    /// Marks the slot free; its number is reused, its contents stay. A
    /// handle the table started with is not closed.
    pub fn close(&mut self, handle: KvHandle) -> Result<()> {
        let index = handle as usize;
        check_as(index >= self.started, Cause::Refused, STARTING_HANDLES_STAY)?;
        check_as(
            index < self.buckets.len() && self.buckets[index].mode != KvMode::None,
            Cause::Refused,
            "Invalid bucket",
        )?;
        self.buckets[index].mode = KvMode::None;
        Ok(())
    }

    /// C++ `operator[]`.
    pub fn get(&self, handle: KvHandle) -> Result<&Bucket> {
        let index = handle as usize;
        check_as(
            index < self.buckets.len() && self.buckets[index].mode != KvMode::None,
            Cause::Refused,
            "Invalid bucket",
        )?;
        Ok(&self.buckets[index])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: u32 = psibase::WasmConfigRow::MAX_HANDLES;
    const TOO_MANY: &str = "Too many database handles";
    const NO_SUCH: &str = "Invalid bucket";

    fn entry(prefix: &[u8], mode: KvMode) -> Bucket {
        Bucket {
            db: DbId::Service,
            prefix: prefix.to_vec(),
            mode,
        }
    }

    /// A table as an instance's is made: two entries, the second read only.
    fn started() -> BucketSet {
        BucketSet::starting_with(vec![
            entry(b"own rows", KvMode::ReadWrite),
            entry(b"family", KvMode::Read),
        ])
    }

    fn refusal<T: std::fmt::Debug>(result: Result<T>) -> (String, Option<Cause>) {
        let error = result.expect_err("refused");
        (error.what(), error.cause())
    }

    fn open(table: &mut BucketSet, prefix: &[u8]) -> Result<KvHandle> {
        table.open(DbId::Service, prefix.to_vec(), KvMode::Read, LIMIT)
    }

    #[test]
    fn the_starting_entries_have_the_first_numbers_and_stay() {
        let mut table = started();
        assert_eq!(
            table.get(0).unwrap(),
            &entry(b"own rows", KvMode::ReadWrite)
        );
        assert_eq!(table.get(1).unwrap(), &entry(b"family", KvMode::Read));
        // Neither is closed, and the refusal changes nothing
        for handle in [0, 1] {
            assert_eq!(
                refusal(table.close(handle)),
                (STARTING_HANDLES_STAY.to_string(), Some(Cause::Refused)),
                "close({handle})"
            );
        }
        assert_eq!(
            table.get(0).unwrap(),
            &entry(b"own rows", KvMode::ReadWrite)
        );
        assert_eq!(table.get(1).unwrap(), &entry(b"family", KvMode::Read));
        // so their numbers are never given to another handle
        assert_eq!(open(&mut table, b"a").unwrap(), 2);
        assert_eq!(open(&mut table, b"b").unwrap(), 3);
        // A handle opened later is closed as before, once
        table.close(2).unwrap();
        assert_eq!(
            refusal(table.close(2)),
            (NO_SUCH.to_string(), Some(Cause::Refused))
        );
        assert_eq!(
            refusal(table.close(4)),
            (NO_SUCH.to_string(), Some(Cause::Refused))
        );
        assert_eq!(open(&mut table, b"c").unwrap(), 2, "the lowest free number");
        assert_eq!(table.get(2).unwrap().prefix, b"c");
    }

    /// A table that started with nothing (a verify run's) is as it was:
    /// number 0 is no handle until one is opened, and that one is closed.
    #[test]
    fn a_table_that_starts_empty_has_no_handle_that_stays() {
        let mut table = BucketSet::starting_with(Vec::new());
        for handle in [0, 1] {
            assert_eq!(
                refusal(table.close(handle)),
                (NO_SUCH.to_string(), Some(Cause::Refused))
            );
            assert_eq!(
                refusal(table.get(handle).map(|_| ())),
                (NO_SUCH.to_string(), Some(Cause::Refused))
            );
        }
        assert_eq!(open(&mut table, b"a").unwrap(), 0);
        table.close(0).unwrap();
        assert_eq!(open(&mut table, b"b").unwrap(), 0);
    }

    #[test]
    fn the_starting_entries_count_against_the_limit_of_open() {
        let mut table = started();
        for number in 2..LIMIT {
            assert_eq!(open(&mut table, b"p").unwrap(), number);
        }
        assert_eq!(table.buckets.len(), LIMIT as usize);
        assert_eq!(
            refusal(open(&mut table, b"p")),
            (TOO_MANY.to_string(), Some(Cause::Limit))
        );
        // One closed, one opened: its number
        table.close(40).unwrap();
        assert_eq!(open(&mut table, b"q").unwrap(), 40);
        assert_eq!(
            refusal(open(&mut table, b"p")),
            (TOO_MANY.to_string(), Some(Cause::Limit))
        );
    }

    #[test]
    fn imported_entries_go_after_the_starting_ones() {
        let imported = |count: usize| -> Vec<Bucket> {
            (0..count)
                .map(|i| entry(&[b'i', i as u8], KvMode::ReadWrite))
                .collect()
        };
        let mut table = started();
        let mut source = imported(2);
        assert_eq!(table.add(&mut source, LIMIT).unwrap(), [2, 3]);
        assert!(source.is_empty());
        assert_eq!(table.get(0).unwrap().prefix, b"own rows");
        assert_eq!(table.get(1).unwrap().prefix, b"family");
        assert_eq!(table.get(2).unwrap().prefix, [b'i', 0]);
        // A free number between is used first, the starting ones never
        table.close(2).unwrap();
        assert_eq!(table.add(&mut imported(3), LIMIT).unwrap(), [2, 4, 5]);
        // The limit counts the two: 6 are held, so 58 more fit and 59 do not
        assert_eq!(
            refusal(table.clone().add(&mut imported(59), LIMIT)),
            (TOO_MANY.to_string(), Some(Cause::Limit))
        );
        let numbers = table.add(&mut imported(58), LIMIT).unwrap();
        assert_eq!(numbers, (6..64).collect::<Vec<KvHandle>>());
        assert_eq!(
            refusal(table.add(&mut imported(1), LIMIT)),
            (TOO_MANY.to_string(), Some(Cause::Limit))
        );
    }
}
