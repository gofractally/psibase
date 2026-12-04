//! The ring file `health.ring` (`doc/node-files/health-ring.md`, "The ring
//! file"): a header of 4096 bytes, then `capacity` records of 384 bytes. The
//! record of unix second `t` lies in slot `t mod capacity`.
//!
//! A slot holds second `t` only if the record in it says so: its time is
//! `t` and its check is right. Anything else in the slot (zeros, a record of
//! a week before, a torn write) is "no record for `t`".
//!
//! One writer (the sampler thread), any number of readers; all through
//! `pread`/`pwrite` on one descriptor, no lock, no `fsync`: the last second
//! before a power loss may be lost.

use super::record::{is_valid, time_of, RECORD_SIZE};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "health.ring";
pub const MAGIC: [u8; 8] = *b"psihlth1";
pub const VERSION: u16 = 1;
pub const HEADER_SIZE: usize = 4096;
/// A week of seconds.
pub const CAPACITY: u32 = 604_800;
/// The capacity of the example file `ring-small.bin` and of tests. A node
/// never uses it.
pub const TEST_CAPACITY: u32 = 16;
pub const INTERVAL_MS: u32 = 1000;
/// Where the recorder's on/off byte lies in the header.
pub const ENABLED_OFFSET: u64 = 32;

/// The header of a new file.
pub fn header(capacity: u32, created: u64, enabled: bool) -> [u8; HEADER_SIZE] {
    let mut h = [0u8; HEADER_SIZE];
    h[0..8].copy_from_slice(&MAGIC);
    h[8..10].copy_from_slice(&VERSION.to_le_bytes());
    h[10..12].copy_from_slice(&(RECORD_SIZE as u16).to_le_bytes());
    h[12..16].copy_from_slice(&(HEADER_SIZE as u32).to_le_bytes());
    h[16..20].copy_from_slice(&capacity.to_le_bytes());
    h[20..24].copy_from_slice(&INTERVAL_MS.to_le_bytes());
    h[24..32].copy_from_slice(&created.to_le_bytes());
    h[32] = enabled as u8;
    h
}

/// Why a header is not this format's, or `None` if it is. The created time
/// and the enabled byte are not judged (any non-zero byte is "enabled").
pub fn header_fault(h: &[u8], capacity: u32) -> Option<&'static str> {
    if h.len() < HEADER_SIZE {
        return Some("shorter than a header");
    }
    let u16_at = |at: usize| u16::from_le_bytes([h[at], h[at + 1]]);
    let u32_at = |at: usize| u32::from_le_bytes([h[at], h[at + 1], h[at + 2], h[at + 3]]);
    if h[0..8] != MAGIC {
        Some("not the magic")
    } else if u16_at(8) != VERSION {
        Some("another version")
    } else if u16_at(10) as usize != RECORD_SIZE {
        Some("another record size")
    } else if u32_at(12) as usize != HEADER_SIZE {
        Some("another header size")
    } else if u32_at(16) != capacity {
        Some("another capacity")
    } else if u32_at(20) != INTERVAL_MS {
        Some("another interval")
    } else {
        None
    }
}

/// What [`Ring::open`] found.
#[derive(Debug, PartialEq, Eq)]
pub enum Opened {
    /// The file was there and is this format's.
    Existing,
    /// There was no file.
    Created,
    /// The file was not this format's (the reason): it was renamed to the
    /// path given and a new one made.
    Replaced(&'static str, PathBuf),
}

pub struct Ring {
    file: File,
    path: PathBuf,
    capacity: u32,
}

impl Ring {
    pub fn file_size(capacity: u32) -> u64 {
        HEADER_SIZE as u64 + capacity as u64 * RECORD_SIZE as u64
    }

    /// Opens `path`, or makes it. A file that is not a ring of this version,
    /// record size, header size, capacity and interval, or whose length is
    /// not header + capacity records, is renamed to
    /// `<path>.bad-<now, unix seconds>` and a new file is made. A new file
    /// has the recorder enabled and is sparse: no record's block exists
    /// until the record is written.
    pub fn open(path: &Path, capacity: u32, now: u64) -> io::Result<(Ring, Opened)> {
        let mut opened = Opened::Created;
        match OpenOptions::new().read(true).write(true).open(path) {
            Ok(file) => {
                let mut h = [0u8; HEADER_SIZE];
                let fault = match file.read_exact_at(&mut h, 0) {
                    Err(_) => Some("shorter than a header"),
                    Ok(()) => header_fault(&h, capacity).or_else(|| {
                        let length = file.metadata().map(|m| m.len()).unwrap_or(0);
                        (length != Self::file_size(capacity)).then_some("another length")
                    }),
                };
                match fault {
                    None => {
                        return Ok((
                            Ring {
                                file,
                                path: path.to_path_buf(),
                                capacity,
                            },
                            Opened::Existing,
                        ))
                    }
                    Some(why) => {
                        drop(file);
                        let mut aside = path.as_os_str().to_os_string();
                        aside.push(format!(".bad-{now}"));
                        let aside = PathBuf::from(aside);
                        std::fs::rename(path, &aside)?;
                        opened = Opened::Replaced(why, aside);
                    }
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let file = OpenOptions::new().read(true).write(true).create_new(true).open(path)?;
        file.set_len(Self::file_size(capacity))?;
        file.write_all_at(&header(capacity, now, true), 0)?;
        Ok((
            Ring {
                file,
                path: path.to_path_buf(),
                capacity,
            },
            opened,
        ))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn capacity(&self) -> u32 {
        self.capacity
    }
    /// The slot of unix second `second`.
    pub fn slot(&self, second: u64) -> u32 {
        (second % self.capacity as u64) as u32
    }
    fn offset(&self, slot: u32) -> u64 {
        HEADER_SIZE as u64 + slot as u64 * RECORD_SIZE as u64
    }

    /// The header's `created`.
    pub fn created(&self) -> io::Result<u64> {
        let mut b = [0u8; 8];
        self.file.read_exact_at(&mut b, 24)?;
        Ok(u64::from_le_bytes(b))
    }
    /// The recorder byte of the header: any value but 0 is "on".
    pub fn enabled(&self) -> io::Result<bool> {
        let mut b = [0u8; 1];
        self.file.read_exact_at(&mut b, ENABLED_OFFSET)?;
        Ok(b[0] != 0)
    }
    /// Writes the recorder byte (1 or 0).
    pub fn set_enabled(&self, enabled: bool) -> io::Result<()> {
        self.file.write_all_at(&[enabled as u8], ENABLED_OFFSET)
    }

    /// Writes a record into the slot of its time. One `pwrite`, no `fsync`.
    pub fn write(&self, record: &[u8; RECORD_SIZE]) -> io::Result<()> {
        self.file.write_all_at(record, self.offset(self.slot(time_of(record))))
    }
    /// What lies in `slot`, whatever it is.
    pub fn read_slot(&self, slot: u32) -> io::Result<[u8; RECORD_SIZE]> {
        let mut b = [0u8; RECORD_SIZE];
        self.file.read_exact_at(&mut b, self.offset(slot % self.capacity))?;
        Ok(b)
    }
    /// The record of `second`, if its slot holds it.
    pub fn read(&self, second: u64) -> io::Result<Option<[u8; RECORD_SIZE]>> {
        let b = self.read_slot(self.slot(second))?;
        Ok((time_of(&b) == second && is_valid(&b)).then_some(b))
    }
    /// Calls `each` with every record of the seconds `from..to`, oldest
    /// first. `to - from` may not exceed the capacity (a slot would be asked
    /// for twice). Reads the slots in runs of up to 1024.
    pub fn for_each(
        &self,
        from: u64,
        to: u64,
        mut each: impl FnMut(&[u8; RECORD_SIZE]),
    ) -> io::Result<()> {
        assert!(to.saturating_sub(from) <= self.capacity as u64);
        const RUN: u64 = 1024;
        let mut buffer = vec![0u8; RUN as usize * RECORD_SIZE];
        let mut second = from;
        while second < to {
            let slot = self.slot(second);
            // up to the end of the range, of the file, and of the buffer
            let run = (to - second).min((self.capacity - slot) as u64).min(RUN);
            let bytes = &mut buffer[..run as usize * RECORD_SIZE];
            self.file.read_exact_at(bytes, self.offset(slot))?;
            for (i, chunk) in bytes.chunks_exact(RECORD_SIZE).enumerate() {
                let record: &[u8; RECORD_SIZE] = chunk.try_into().expect("a record");
                if time_of(record) == second + i as u64 && is_valid(record) {
                    each(record);
                }
            }
            second += run;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::record::Record;
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("psinode-health-ring-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn record(time: u64, seq: u32) -> [u8; RECORD_SIZE] {
        Record {
            time,
            seq,
            ..Record::default()
        }
        .encode()
    }

    #[test]
    fn a_new_file_has_the_header_and_the_full_length_and_opens_again() {
        let dir = dir("create");
        let path = dir.join(FILE_NAME);
        let (ring, opened) = Ring::open(&path, CAPACITY, 1_800_000_000).unwrap();
        assert_eq!(opened, Opened::Created);
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 232_247_296);
        let mut h = [0u8; HEADER_SIZE];
        ring.file.read_exact_at(&mut h, 0).unwrap();
        assert_eq!(&h[0..8], b"psihlth1");
        assert_eq!(h[8..24], [1, 0, 0x80, 1, 0, 0x10, 0, 0, 0x80, 0x3a, 9, 0, 0xe8, 3, 0, 0]);
        assert_eq!(u64::from_le_bytes(h[24..32].try_into().unwrap()), 1_800_000_000);
        assert_eq!(h[32], 1);
        assert!(h[33..].iter().all(|b| *b == 0));
        assert!(ring.enabled().unwrap());
        ring.set_enabled(false).unwrap();
        ring.write(&record(1_800_000_123, 7)).unwrap();
        drop(ring);

        let (ring, opened) = Ring::open(&path, CAPACITY, 1_800_000_500).unwrap();
        assert_eq!(opened, Opened::Existing);
        assert!(!ring.enabled().unwrap(), "the setting is the file's");
        assert_eq!(ring.created().unwrap(), 1_800_000_000);
        assert_eq!(Record::decode(&ring.read(1_800_000_123).unwrap().unwrap()).seq, 7);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_foreign_file_is_put_aside_and_a_new_one_made() {
        let dir = dir("foreign");
        let path = dir.join(FILE_NAME);
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("shorter than a header", b"something else".to_vec()),
            ("not the magic", vec![7u8; Ring::file_size(TEST_CAPACITY) as usize]),
            ("another version", {
                let mut h = header(TEST_CAPACITY, 5, true).to_vec();
                h[8] = 2;
                h
            }),
            ("another record size", {
                let mut h = header(TEST_CAPACITY, 5, true).to_vec();
                h[10..12].copy_from_slice(&256u16.to_le_bytes());
                h
            }),
            ("another capacity", header(CAPACITY, 5, true).to_vec()),
            ("another length", header(TEST_CAPACITY, 5, true).to_vec()),
        ];
        for (i, (why, bytes)) in cases.into_iter().enumerate() {
            std::fs::write(&path, &bytes).unwrap();
            let now = 1_800_000_000 + i as u64;
            let (ring, opened) = Ring::open(&path, TEST_CAPACITY, now).unwrap();
            let aside = dir.join(format!("health.ring.bad-{now}"));
            assert_eq!(opened, Opened::Replaced(why, aside.clone()));
            assert_eq!(std::fs::read(&aside).unwrap(), bytes, "the old file is kept as it was");
            assert_eq!(std::fs::metadata(&path).unwrap().len(), Ring::file_size(TEST_CAPACITY));
            assert!(ring.enabled().unwrap());
            assert_eq!(ring.created().unwrap(), now);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_record_lies_in_the_slot_of_its_second_and_the_ring_wraps() {
        let dir = dir("slots");
        let path = dir.join(FILE_NAME);
        let (ring, _) = Ring::open(&path, TEST_CAPACITY, 1).unwrap();
        // seconds 1000..1020 into 16 slots: 1000..1004 are overwritten by 1016..1020
        for second in 1000..1020u64 {
            ring.write(&record(second, second as u32)).unwrap();
        }
        let file = std::fs::read(&path).unwrap();
        for second in 1004..1020u64 {
            let at = HEADER_SIZE + (second % 16) as usize * RECORD_SIZE;
            assert_eq!(&file[at..at + 8], &second.to_le_bytes());
            assert_eq!(Record::decode(&ring.read(second).unwrap().unwrap()).seq, second as u32);
        }
        for second in 1000..1004u64 {
            assert!(ring.read(second).unwrap().is_none(), "its slot holds a later second");
        }
        assert!(ring.read(1020).unwrap().is_none(), "the slot holds 1004");
        // a run over the wrap, oldest first
        let mut seen = Vec::new();
        ring.for_each(1004, 1020, |r| seen.push(time_of(r))).unwrap();
        assert_eq!(seen, (1004..1020).collect::<Vec<_>>());
        // a record whose check is wrong is no record
        let mut bad = record(1010, 1);
        bad[100] ^= 0x40;
        ring.write(&bad).unwrap();
        assert!(ring.read(1010).unwrap().is_none());
        let mut seen = Vec::new();
        ring.for_each(1008, 1013, |r| seen.push(time_of(r))).unwrap();
        assert_eq!(seen, [1008, 1009, 1011, 1012]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
