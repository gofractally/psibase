//! Ordered in-memory service tables for the PsiDE test chain.
//!
//! One Rows per chain, one Handles per service instance. The calling host
//! enforces kvOpen privilege and run-mode policy. The deployed db service
//! grants ordinary services access by exporting scoped handles. Keep full
//! keys in the map, but return only the suffix after a handle's prefix.
//!
//! Protocol references: psinode-native/{bucket_set,native_functions}.rs,
//! psibase/src/scan_result.rs and doc/consensus/host-api-vectors.

use std::collections::BTreeMap;
use std::ops::Bound::{Excluded, Included, Unbounded};

type Key = (u32, Vec<u8>);
pub type Rows = BTreeMap<Key, Vec<u8>>;

const MAX_HANDLES: usize = 64;
const MAX_KEY: usize = 128;
const MAX_VALUE: usize = 8 << 20;
const READ: u32 = 1;
const WRITE: u32 = 2;

#[derive(Debug, Clone)]
pub struct Bucket {
    db: u32,
    prefix: Vec<u8>,
    mode: u32,
}

impl Bucket {
    fn key(&self, suffix: &[u8]) -> Result<Key, String> {
        if suffix.len() > MAX_KEY - self.prefix.len() {
            return Err("key is too big".into());
        }
        let mut key = self.prefix.clone();
        key.extend_from_slice(suffix);
        Ok((self.db, key))
    }

    fn check(&self, permission: u32) -> Result<(), String> {
        if self.mode & permission == 0 {
            let op = if permission == READ {
                "read from"
            } else {
                "write to"
            };
            let mut prefix = String::new();
            for b in &self.prefix {
                use std::fmt::Write;
                let _ = write!(prefix, "{b:02X}");
            }
            return Err(format!(
                "Cannot {op} this db handle db={} prefix={prefix} mode={}",
                self.db, self.mode
            ));
        }
        Ok(())
    }

    // Iteration is confined to this bucket, even at the last database, an
    // all-ff prefix or a reversed range. Stop as soon as the visitor asks.
    fn walk<'a>(
        &self,
        rows: &'a Rows,
        lower: &[u8],
        upper: &[u8],
        flags: u32,
        mut visit: impl FnMut(&'a [u8], &'a [u8]) -> bool,
    ) -> Result<(), String> {
        if flags & !7 != 0 {
            return Err("unknown flags of a range".into());
        }
        self.check(READ)?;
        let mut low = self.key(lower)?;
        if flags & 2 != 0 {
            low.1.push(0);
        }
        let high = if upper.is_empty() {
            // Smallest key above the whole prefix.
            if let Some(i) = self.prefix.iter().rposition(|x| *x != 255) {
                let mut end = self.prefix[..=i].to_vec();
                end[i] += 1;
                Excluded((self.db, end))
            } else if let Some(next_db) = self.db.checked_add(1) {
                Excluded((next_db, vec![]))
            } else {
                Unbounded
            }
        } else {
            let mut end = self.key(upper)?;
            if flags & 4 != 0 {
                end.1.push(0);
            }
            if low >= end {
                return Ok(());
            }
            Excluded(end)
        };
        let mut iter = rows.range((Included(low), high));
        while let Some(((_, key), value)) = if flags & 1 == 0 {
            iter.next()
        } else {
            iter.next_back()
        } {
            if !visit(&key[self.prefix.len()..], value) {
                break;
            }
        }
        Ok(())
    }
}

#[derive(Default, Debug, Clone)]
pub struct Handles(
    Vec<Option<Bucket>>,
    pub std::cell::RefCell<crate::meter::Rows>,
);

impl Handles {
    fn bucket(&self, handle: u32) -> Result<&Bucket, String> {
        self.0
            .get(handle as usize)
            .and_then(Option::as_ref)
            .ok_or_else(|| "Invalid bucket".into())
    }

    pub fn open(&mut self, db: u32, prefix: Vec<u8>, mode: u32) -> Result<u32, String> {
        if prefix.len() > MAX_KEY {
            return Err("key is too big".into());
        }
        if !(1..=3).contains(&mode) {
            return Err("Invalid mode".into());
        }
        let bucket = Bucket { db, prefix, mode };
        // Handle numbers are observable. Always reuse the lowest free one.
        if let Some(i) = self.0.iter().position(Option::is_none) {
            self.0[i] = Some(bucket);
            return Ok(i as u32);
        }
        if self.0.len() == MAX_HANDLES {
            return Err("Too many database handles".into());
        }
        self.0.push(Some(bucket));
        Ok((self.0.len() - 1) as u32)
    }

    pub fn open_at(&mut self, handle: u32, prefix: Vec<u8>, mode: u32) -> Result<u32, String> {
        let bucket = self.bucket(handle)?;
        let (db, prefix) = bucket.key(&prefix)?;
        if bucket.mode & mode != mode {
            return Err("Cannot increase permissions".into());
        }
        self.open(db, prefix, mode)
    }

    pub fn close(&mut self, handle: u32) -> Result<(), String> {
        self.bucket(handle)?;
        self.0[handle as usize] = None;
        Ok(())
    }

    pub fn export(&self, data: &[u8]) -> Result<Vec<Bucket>, String> {
        // pSSZ Vec<u32> has no leading count.
        let (ids, tail) = data.as_chunks::<4>();
        if !tail.is_empty() {
            return Err("Expected list of handles".into());
        }
        if ids.len() > MAX_HANDLES {
            return Err("Too many handles exported".into());
        }
        ids.iter()
            .map(|&bytes| self.bucket(u32::from_le_bytes(bytes)).cloned())
            .collect()
    }

    pub fn import(&mut self, buckets: Vec<Bucket>) -> Result<Vec<u8>, String> {
        if buckets.len() > MAX_HANDLES - self.0.iter().flatten().count() {
            return Err("Too many database handles".into());
        }
        let mut ids = Vec::with_capacity(4 * buckets.len());
        for b in buckets {
            let h = self.open(b.db, b.prefix, b.mode)?;
            ids.extend_from_slice(&h.to_le_bytes());
        }
        Ok(ids)
    }

    // Host applies offset to the copy, returning the original length.
    pub fn get(&self, rows: &Rows, h: u32, key: &[u8]) -> Result<Option<Vec<u8>>, String> {
        let b = self.bucket(h)?;
        b.check(READ)?;
        let v = rows.get(&b.key(key)?);
        let mut m = self.1.borrow_mut();
        m.gets += 1;
        m.rows_read += u64::from(v.is_some());
        Ok(v.cloned())
    }

    pub fn put(
        &self,
        rows: &mut Rows,
        h: u32,
        key: &[u8],
        value: &[u8],
        flags: u32,
    ) -> Result<i64, String> {
        if flags > 2 {
            return Err("kvPut: unknown flags".into());
        }
        let b = self.bucket(h)?;
        let write_only = b.mode & READ == 0;
        if write_only && flags != 0 {
            return Err("kvPut: a database that is not read takes no condition".into());
        }
        b.check(WRITE)?;
        let key = b.key(key)?;
        if value.len() > MAX_VALUE {
            return Err("value is too big".into());
        }
        let was = if write_only {
            -2
        } else {
            rows.get(&key).map_or(-1, |v| v.len() as i64)
        };
        if flags == 0 || (flags == 1 && was < 0) || (flags == 2 && was >= 0) {
            let old = rows.insert(key, value.to_vec());
            self.1.borrow_mut().write(old.as_ref(), value);
        }
        Ok(was)
    }

    pub fn remove(&self, rows: &mut Rows, h: u32, key: &[u8]) -> Result<(), String> {
        let b = self.bucket(h)?;
        b.check(WRITE)?;
        self.1.borrow_mut().rows_removed += u64::from(rows.remove(&b.key(key)?).is_some());
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn scan(
        &self,
        rows: &Rows,
        h: u32,
        lower: &[u8],
        upper: &[u8],
        flags: u32,
        dest_size: i32,
        max_rows: u32,
        max_value: u32,
    ) -> Result<Vec<u8>, String> {
        if max_rows == 0 {
            return Err("kvScan: maxRows is 0".into());
        }
        let limit = max_rows.min(64) as usize;
        let room = if dest_size == 0 {
            usize::MAX
        } else {
            dest_size.unsigned_abs() as usize
        };
        if room < FIXED {
            return Err("kvScan: the destination holds no result".into());
        }
        let mut scan = Scan::default();
        self.bucket(h)?.walk(rows, lower, upper, flags, |k, v| {
            let copied = &v[..v.len().min(max_value as usize)];
            let size =
                scan.size() + 4 + 2 + k.len() + if max_value > 0 { 4 + copied.len() } else { 0 };
            if size > room {
                scan.more = true;
                scan.need = size as u32;
                return false;
            }
            scan.sizes.push(v.len() as u32);
            scan.keys.push(k);
            if max_value > 0 {
                scan.values.push(copied);
            }
            scan.variable = size - FIXED;
            // The protocol sets more at the limit without reading one ahead.
            scan.more = scan.sizes.len() == limit;
            !scan.more
        })?;
        let mut m = self.1.borrow_mut();
        m.scans += 1;
        m.rows_read += scan.sizes.len() as u64;
        Ok(scan.pack())
    }

    pub fn remove_range(
        &self,
        rows: &mut Rows,
        h: u32,
        lower: &[u8],
        upper: &[u8],
        flags: u32,
        max_rows: u32,
    ) -> Result<i64, String> {
        if max_rows == 0 {
            return Err("kvRemoveRange: maxRows is 0".into());
        }
        let limit = max_rows.min(1024) as usize;
        let mut keys = Vec::new();
        self.bucket(h)?.walk(rows, lower, upper, flags, |k, _| {
            keys.push(k.to_vec());
            keys.len() < limit
        })?;
        for key in &keys {
            self.remove(rows, h, key)?;
        }
        Ok((i64::from(keys.len() == limit) << 32) | keys.len() as i64)
    }
}

// pSSZ ScanResult fixed fields: more (1), need (4), three offsets (12).
const FIXED: usize = 17;
#[derive(Default)]
struct Scan<'a> {
    more: bool,
    need: u32,
    sizes: Vec<u32>,
    keys: Vec<&'a [u8]>,
    values: Vec<&'a [u8]>,
    variable: usize,
}

impl Scan<'_> {
    fn size(&self) -> usize {
        FIXED + self.variable
    }

    fn pack(self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.size());
        let keys_at = FIXED + 4 * self.sizes.len();
        let values_at =
            keys_at + 2 * self.keys.len() + self.keys.iter().map(|k| k.len()).sum::<usize>();
        out.push(u8::from(self.more));
        out.extend_from_slice(&self.need.to_le_bytes());
        for offset in [FIXED, keys_at, values_at] {
            out.extend_from_slice(&(offset as u32).to_le_bytes());
        }
        for n in self.sizes {
            out.extend_from_slice(&n.to_le_bytes());
        }
        // The two lists have distinct offset widths, relative to each list.
        // Keys are bounded to 64 * (2 + 128) < 2^16.
        let mut offset = 2 * self.keys.len();
        for k in &self.keys {
            out.extend_from_slice(&(offset as u16).to_le_bytes());
            offset += k.len();
        }
        for k in self.keys {
            out.extend_from_slice(k);
        }
        offset = 4 * self.values.len();
        for v in &self.values {
            out.extend_from_slice(&(offset as u32).to_le_bytes());
            offset += v.len();
        }
        for v in self.values {
            out.extend_from_slice(v);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: impl AsRef<[u8]>) -> String {
        bytes.as_ref().iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn scopes_and_transfer() {
        let (mut db, mut svc, mut rows) = (Handles::default(), Handles::default(), Rows::new());
        let all = db.open(0, b"alice".to_vec(), 3).unwrap();
        let leaf = db.open_at(all, b"/".to_vec(), 1).unwrap();
        assert_eq!(all, 0);
        assert_eq!(leaf, 1);
        assert!(db.open_at(leaf, vec![], 3).is_err());
        assert!(db.open_at(leaf, vec![0; 123], 1).is_err());
        db.put(&mut rows, all, b"/x", b"data", 0).unwrap();
        let handles = db.export(&[1, 0, 0, 0, 0, 0, 0, 0]).unwrap();
        db.close(leaf).unwrap();
        assert!(db.close(leaf).is_err());
        assert!(db.export(&[1, 0, 0, 0]).is_err());
        assert!(db.export(&[0, 0, 0]).is_err());
        svc.open(1, b"alice/".to_vec(), 1).unwrap();
        svc.open(2, vec![], 3).unwrap();
        svc.close(0).unwrap();
        assert_eq!(svc.import(handles).unwrap(), [0, 0, 0, 0, 2, 0, 0, 0]);
        assert_eq!(svc.get(&rows, 0, b"x").unwrap(), Some(b"data".to_vec()));
        assert!(svc.remove(&mut rows, 0, b"x").is_err());
        assert_eq!(svc.get(&rows, 2, b"/x").unwrap(), Some(b"data".to_vec()));
        assert_eq!(svc.get(&rows, 1, b"alice/x").unwrap(), None);
        for i in 3..MAX_HANDLES as u32 {
            assert_eq!(svc.open(0, vec![], 1).unwrap(), i);
        }
        assert!(svc.open(0, vec![], 1).is_err());
        svc.close(5).unwrap();
        svc.close(3).unwrap();
        assert_eq!(svc.open(1, vec![], 2).unwrap(), 3);
        assert_eq!(svc.open(1, vec![], 2).unwrap(), 5);
    }

    #[test]
    fn write_conditions_and_limits() {
        let (mut db, mut rows) = (Handles::default(), Rows::new());
        let h = db.open(0, vec![0; 127], 3).unwrap();
        assert!(db.put(&mut rows, h, b"xx", b"", 2).is_err());
        assert!(db.put(&mut rows, h, b"x", b"", 3).is_err());
        assert_eq!(db.put(&mut rows, h, b"x", b"", 2).unwrap(), -1);
        assert_eq!(db.get(&rows, h, b"x").unwrap(), None);
        assert_eq!(db.put(&mut rows, h, b"x", b"", 1).unwrap(), -1);
        assert_eq!(db.put(&mut rows, h, b"x", b"x", 1).unwrap(), 0);
        assert_eq!(db.get(&rows, h, b"x").unwrap(), Some(vec![]));
        assert_eq!(db.put(&mut rows, h, b"x", b"new", 2).unwrap(), 0);
        assert_eq!(db.put(&mut rows, h, b"x", b"updated", 0).unwrap(), 3);
        let w = db.open_at(h, vec![], 2).unwrap();
        assert!(db.get(&rows, w, b"x").is_err());
        assert!(db.put(&mut rows, w, b"x", b"bad", 1).is_err());
        assert_eq!(db.put(&mut rows, w, b"x", b"ok", 0).unwrap(), -2);
        db.remove(&mut rows, w, b"x").unwrap();
        assert!(rows.is_empty());
    }

    #[test]
    fn consensus_scan_vectors() {
        // Expected bytes from Psibase's doc/consensus/host-api-vectors/scan-result.json.
        let (mut db, mut rows) = (Handles::default(), Rows::new());
        let h = db.open(0, b"test/".to_vec(), 3).unwrap();
        let scan = |r: &Rows, dest, max_rows, max_value| {
            hex(db
                .scan(r, h, b"", b"", 0, dest, max_rows, max_value)
                .unwrap())
        };
        assert_eq!(scan(&rows, 0, 10, 0), "0000000000110000001100000011000000");
        db.put(&mut rows, h, b"", b"abcde", 0).unwrap();
        assert_eq!(
            scan(&rows, 0, 10, 0),
            "0000000000110000001500000017000000050000000200"
        );
        db.put(&mut rows, h, b"", b"", 0).unwrap();
        assert_eq!(
            scan(&rows, 0, 10, 100),
            "000000000011000000150000001700000000000000020004000000"
        );
        rows.clear();
        let val = [0x80, 0x9f, 0xbe, 0xdd, 0xfc, 0x1b, 0x3a];
        db.put(&mut rows, h, b"key", &val, 0).unwrap();
        assert_eq!(
            scan(&rows, 0, 10, 100),
            "000000000011000000150000001a0000000700000002006b657904000000809fbeddfc1b3a"
        );
        assert_eq!(scan(&rows, -29, 10, 0), scan(&rows, 29, 10, 0));
        assert_eq!(
            scan(&rows, -29, 10, 100),
            "0125000000110000001100000011000000"
        );
        rows.clear();
        let mut a = vec![0; 70_000];
        a[..4].copy_from_slice(&val[..4]);
        db.put(&mut rows, h, b"a", &a, 0).unwrap();
        db.put(&mut rows, h, b"b", &val[1..4], 0).unwrap();
        assert_eq!(scan(&rows,0,2,4), "010000000011000000190000001f0000007011010003000000040005006162080000000c000000809fbedd9fbedd");
        assert!(db.scan(&rows, h, b"", b"", 0, 16, 2, 4).is_err());
        assert!(db.scan(&rows, h, b"", b"", 0, -16, 2, 4).is_err());
        assert!(db.scan(&rows, h, b"", b"", 0, 0, 0, 4).is_err());
        assert!(db.scan(&rows, h, b"", b"", 8, 0, 1, 4).is_err());
    }

    #[test]
    fn ordered_boundaries_and_deletion() {
        for (id, prefix) in [(0, vec![0, 255]), (1, vec![255]), (u32::MAX, vec![255])] {
            let (mut db, mut rows) = (Handles::default(), Rows::new());
            let h = db.open(id, prefix.clone(), 3).unwrap();
            for k in [b"".as_slice(), b"a", b"a\0", b"b", b"b\0", b"c"] {
                db.put(&mut rows, h, k, b"data", 0).unwrap();
            }
            rows.insert((id.wrapping_add(1), prefix.clone()), vec![]);
            rows.insert((id, vec![1]), vec![]);
            let keys = |r: &Rows, lo: &[u8], hi: &[u8], f| {
                let mut ks = vec![];
                db.bucket(h)
                    .unwrap()
                    .walk(r, lo, hi, f, |k, _| {
                        ks.push(hex(k));
                        true
                    })
                    .unwrap();
                ks
            };
            assert_eq!(
                keys(&rows, b"", b"", 0),
                ["", "61", "6100", "62", "6200", "63"]
            );
            assert_eq!(keys(&rows, b"a", b"b", 0), ["61", "6100"]);
            assert_eq!(keys(&rows, b"a", b"b", 7), ["62", "6100"]);
            assert_eq!(keys(&rows, b"b", b"b", 4), ["62"]);
            assert!(keys(&rows, b"c", b"b", 4).is_empty());
            assert_eq!(
                db.remove_range(&mut rows, h, b"a", b"b", 7, 2).unwrap(),
                (1_i64 << 32) + 2
            );
            assert_eq!(keys(&rows, b"", b"", 1), ["63", "6200", "61", ""]);
            assert_eq!(db.remove_range(&mut rows, h, b"", b"", 0, 5000).unwrap(), 4);
            assert_eq!(rows.len(), 2);
        }
    }
}
