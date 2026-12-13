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
//!
//! The capacity is the node's `health-span` (gofractally/psibase#2400): a
//! ring of another capacity than the one asked for is made anew with the
//! records that fit ([`resized`]). A node whose record is off has no file.

use super::record::{is_valid, time_of, RECORD_SIZE};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "health.ring";
pub const MAGIC: [u8; 8] = *b"psihlth1";
pub const VERSION: u16 = 1;
pub const HEADER_SIZE: usize = 4096;
/// A week of seconds: the default span, and the longest.
pub const CAPACITY: u32 = 604_800;
/// The longest and the shortest span a node may be configured with
/// (`health-span`; 0 is "no record" and is not a capacity).
pub const MAX_CAPACITY: u32 = CAPACITY;
pub const MIN_CAPACITY: u32 = 60;
/// What is added to the ring's path for the file a resize writes before it
/// takes the ring's name.
pub const RESIZE_SUFFIX: &str = ".resize";
/// The capacity of the example file `ring-small.bin` and of tests. A node
/// never uses it.
pub const TEST_CAPACITY: u32 = 16;
pub const INTERVAL_MS: u32 = 1000;

/// The header of a new file. The byte at offset 32 was the recorder's
/// setting in the first form of the format; it is written as 1 and not
/// read (the setting is the node's configuration: a node whose record is
/// off has no file).
pub fn header(capacity: u32, created: u64) -> [u8; HEADER_SIZE] {
    let mut h = [0u8; HEADER_SIZE];
    h[0..8].copy_from_slice(&MAGIC);
    h[8..10].copy_from_slice(&VERSION.to_le_bytes());
    h[10..12].copy_from_slice(&(RECORD_SIZE as u16).to_le_bytes());
    h[12..16].copy_from_slice(&(HEADER_SIZE as u32).to_le_bytes());
    h[16..20].copy_from_slice(&capacity.to_le_bytes());
    h[20..24].copy_from_slice(&INTERVAL_MS.to_le_bytes());
    h[24..32].copy_from_slice(&created.to_le_bytes());
    h[32] = 1;
    h
}

/// The capacity a header gives, or why the header is not this format's.
/// The created time and the byte at offset 32 are not judged.
pub fn header_capacity(h: &[u8]) -> Result<u32, &'static str> {
    if h.len() < HEADER_SIZE {
        return Err("shorter than a header");
    }
    let u16_at = |at: usize| u16::from_le_bytes([h[at], h[at + 1]]);
    let u32_at = |at: usize| u32::from_le_bytes([h[at], h[at + 1], h[at + 2], h[at + 3]]);
    if h[0..8] != MAGIC {
        Err("not the magic")
    } else if u16_at(8) != VERSION {
        Err("another version")
    } else if u16_at(10) as usize != RECORD_SIZE {
        Err("another record size")
    } else if u32_at(12) as usize != HEADER_SIZE {
        Err("another header size")
    } else if u32_at(16) == 0 {
        Err("no capacity")
    } else if u32_at(20) != INTERVAL_MS {
        Err("another interval")
    } else {
        Ok(u32_at(16))
    }
}

/// Records read at once when a ring is gone through.
const RUN: usize = 1024;

/// Goes through a ring of `old_capacity` records (`read(slot, bytes)`
/// fills `bytes` with whole records from `slot` on) and gives `write` every
/// record a ring of `capacity` records takes over, with its slot there.
/// Returns how many.
///
/// The records kept are those of the last `capacity` seconds up to the
/// newest record the old ring holds: a record is one whose check is right,
/// whose time is not 0 and which lies in the slot of its time; the newest
/// is the one with the greatest time, `n`; those with time > `n - capacity`
/// are kept, each in slot time mod `capacity` (no two of them share a
/// slot).
fn carry_over(
    old_capacity: u32,
    capacity: u32,
    mut read: impl FnMut(u32, &mut [u8]) -> io::Result<()>,
    mut write: impl FnMut(u32, &[u8; RECORD_SIZE]) -> io::Result<()>,
) -> io::Result<u32> {
    let mut buffer = vec![0u8; RUN * RECORD_SIZE];
    let mut each =
        |visit: &mut dyn FnMut(u64, &[u8; RECORD_SIZE]) -> io::Result<()>| -> io::Result<()> {
            let mut slot = 0u32;
            while slot < old_capacity {
                let run = ((old_capacity - slot) as usize).min(RUN);
                let bytes = &mut buffer[..run * RECORD_SIZE];
                read(slot, bytes)?;
                for (i, chunk) in bytes.chunks_exact(RECORD_SIZE).enumerate() {
                    let record: &[u8; RECORD_SIZE] = chunk.try_into().expect("a record");
                    let time = time_of(record);
                    if time != 0
                        && time % old_capacity as u64 == slot as u64 + i as u64
                        && is_valid(record)
                    {
                        visit(time, record)?;
                    }
                }
                slot += run as u32;
            }
            Ok(())
        };
    let mut newest = 0u64;
    each(&mut |time, _| {
        newest = newest.max(time);
        Ok(())
    })?;
    let mut kept = 0;
    each(&mut |time, record| {
        if newest - time < capacity as u64 {
            kept += 1;
            write((time % capacity as u64) as u32, record)?;
        }
        Ok(())
    })?;
    Ok(kept)
}

/// A ring of `capacity` records made from the whole bytes of another ring
/// (`old`: a header and its capacity of records, as [`header_capacity`]
/// and the length say), and the number of records it took over
/// ([`Ring::open`] does the same from file to file). The header is the old
/// one with the new capacity (`created` stays) and 1 at offset 32. Both
/// nodes make the same bytes (`doc/node-files/vectors/health/resize.json`).
pub fn resized(old: &[u8], capacity: u32) -> (Vec<u8>, u32) {
    let old_capacity = ((old.len() - HEADER_SIZE) / RECORD_SIZE) as u32;
    let created = u64::from_le_bytes(old[24..32].try_into().expect("8 bytes"));
    let mut out = vec![0u8; Ring::file_size(capacity) as usize];
    out[..HEADER_SIZE].copy_from_slice(&header(capacity, created));
    let kept = carry_over(
        old_capacity,
        capacity,
        |slot, bytes| {
            let at = HEADER_SIZE + slot as usize * RECORD_SIZE;
            bytes.copy_from_slice(&old[at..at + bytes.len()]);
            Ok(())
        },
        |slot, record| {
            let at = HEADER_SIZE + slot as usize * RECORD_SIZE;
            out[at..at + RECORD_SIZE].copy_from_slice(record);
            Ok(())
        },
    )
    .expect("nothing here fails");
    (out, kept)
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
    /// The file was a ring of another capacity (`from`): a ring of the
    /// capacity asked for took its place, with `kept` of its records.
    Resized { from: u32, kept: u32 },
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

    /// The path of the file a resize of the ring at `path` writes.
    pub fn resize_path(path: &Path) -> PathBuf {
        let mut name = path.as_os_str().to_os_string();
        name.push(RESIZE_SUFFIX);
        PathBuf::from(name)
    }

    /// Opens `path`, or makes it.
    ///
    /// * A file left by a resize that did not finish (`<path>.resize`) is
    ///   removed first.
    /// * A file that is not a ring of this version, record size, header
    ///   size and interval, or whose length is not header + its capacity
    ///   of records, is renamed to `<path>.bad-<now, unix seconds>` and a
    ///   new file is made.
    /// * A ring of another capacity than `capacity` is replaced by one of
    ///   `capacity` that holds its records of the last `capacity` seconds
    ///   up to its newest ([`resized`]): written whole beside it as
    ///   `<path>.resize`, then renamed over it. A stop in between leaves
    ///   the old ring or the new one.
    ///
    /// A new file is sparse: no record's block exists until the record is
    /// written.
    pub fn open(path: &Path, capacity: u32, now: u64) -> io::Result<(Ring, Opened)> {
        let ring = |file| Ring {
            file,
            path: path.to_path_buf(),
            capacity,
        };
        let temporary = Self::resize_path(path);
        match std::fs::remove_file(&temporary) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let mut opened = Opened::Created;
        match OpenOptions::new().read(true).write(true).open(path) {
            Ok(file) => {
                let mut h = [0u8; HEADER_SIZE];
                let found = match file.read_exact_at(&mut h, 0) {
                    Err(_) => Err("shorter than a header"),
                    Ok(()) => header_capacity(&h).and_then(|found| {
                        let length = file.metadata().map(|m| m.len()).unwrap_or(0);
                        if length == Self::file_size(found) {
                            Ok(found)
                        } else {
                            Err("another length")
                        }
                    }),
                };
                match found {
                    Ok(found) if found == capacity => return Ok((ring(file), Opened::Existing)),
                    Ok(found) => {
                        let offset =
                            |slot: u32| HEADER_SIZE as u64 + slot as u64 * RECORD_SIZE as u64;
                        let created = u64::from_le_bytes(h[24..32].try_into().expect("8 bytes"));
                        let new = OpenOptions::new()
                            .read(true)
                            .write(true)
                            .create_new(true)
                            .open(&temporary)?;
                        new.set_len(Self::file_size(capacity))?;
                        new.write_all_at(&header(capacity, created), 0)?;
                        // (only records are written: the rest of the new
                        // file stays a hole)
                        let kept = carry_over(
                            found,
                            capacity,
                            |slot, bytes| file.read_exact_at(bytes, offset(slot)),
                            |slot, record| new.write_all_at(record, offset(slot)),
                        )?;
                        drop(file);
                        std::fs::rename(&temporary, path)?;
                        return Ok((ring(new), Opened::Resized { from: found, kept }));
                    }
                    Err(why) => {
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
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(path)?;
        file.set_len(Self::file_size(capacity))?;
        file.write_all_at(&header(capacity, now), 0)?;
        Ok((ring(file), opened))
    }

    /// Removes the ring file at `path` and what a resize may have left
    /// beside it, each by its own name. `true`: there was a ring file.
    pub fn remove(path: &Path) -> io::Result<bool> {
        for (file, is_ring) in [(Self::resize_path(path), false), (path.to_path_buf(), true)] {
            match std::fs::remove_file(&file) {
                Ok(()) if is_ring => return Ok(true),
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        Ok(false)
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

    /// Writes a record into the slot of its time. One `pwrite`, no `fsync`.
    pub fn write(&self, record: &[u8; RECORD_SIZE]) -> io::Result<()> {
        self.file
            .write_all_at(record, self.offset(self.slot(time_of(record))))
    }
    /// What lies in `slot`, whatever it is.
    pub fn read_slot(&self, slot: u32) -> io::Result<[u8; RECORD_SIZE]> {
        let mut b = [0u8; RECORD_SIZE];
        self.file
            .read_exact_at(&mut b, self.offset(slot % self.capacity))?;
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
        let dir =
            std::env::temp_dir().join(format!("psinode-health-ring-{}-{name}", std::process::id()));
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
        assert_eq!(
            h[8..24],
            [1, 0, 0x80, 1, 0, 0x10, 0, 0, 0x80, 0x3a, 9, 0, 0xe8, 3, 0, 0]
        );
        assert_eq!(
            u64::from_le_bytes(h[24..32].try_into().unwrap()),
            1_800_000_000
        );
        assert_eq!(h[32], 1);
        assert!(h[33..].iter().all(|b| *b == 0));
        ring.write(&record(1_800_000_123, 7)).unwrap();
        drop(ring);

        let (ring, opened) = Ring::open(&path, CAPACITY, 1_800_000_500).unwrap();
        assert_eq!(opened, Opened::Existing);
        assert_eq!(ring.created().unwrap(), 1_800_000_000);
        assert_eq!(
            Record::decode(&ring.read(1_800_000_123).unwrap().unwrap()).seq,
            7
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_foreign_file_is_put_aside_and_a_new_one_made() {
        let dir = dir("foreign");
        let path = dir.join(FILE_NAME);
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("shorter than a header", b"something else".to_vec()),
            (
                "not the magic",
                vec![7u8; Ring::file_size(TEST_CAPACITY) as usize],
            ),
            ("another version", {
                let mut h = header(TEST_CAPACITY, 5).to_vec();
                h[8] = 2;
                h
            }),
            ("another record size", {
                let mut h = header(TEST_CAPACITY, 5).to_vec();
                h[10..12].copy_from_slice(&256u16.to_le_bytes());
                h
            }),
            // (a whole ring of another capacity is not foreign: it is made
            // anew, see below; this one says 604800 and holds no record)
            ("another length", header(CAPACITY, 5).to_vec()),
            ("no capacity", header(0, 5).to_vec()),
            ("another length", header(TEST_CAPACITY, 5).to_vec()),
        ];
        for (i, (why, bytes)) in cases.into_iter().enumerate() {
            std::fs::write(&path, &bytes).unwrap();
            let now = 1_800_000_000 + i as u64;
            let (ring, opened) = Ring::open(&path, TEST_CAPACITY, now).unwrap();
            let aside = dir.join(format!("health.ring.bad-{now}"));
            assert_eq!(opened, Opened::Replaced(why, aside.clone()));
            assert_eq!(
                std::fs::read(&aside).unwrap(),
                bytes,
                "the old file is kept as it was"
            );
            assert_eq!(
                std::fs::metadata(&path).unwrap().len(),
                Ring::file_size(TEST_CAPACITY)
            );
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
            assert_eq!(
                Record::decode(&ring.read(second).unwrap().unwrap()).seq,
                second as u32
            );
        }
        for second in 1000..1004u64 {
            assert!(
                ring.read(second).unwrap().is_none(),
                "its slot holds a later second"
            );
        }
        assert!(ring.read(1020).unwrap().is_none(), "the slot holds 1004");
        // a run over the wrap, oldest first
        let mut seen = Vec::new();
        ring.for_each(1004, 1020, |r| seen.push(time_of(r)))
            .unwrap();
        assert_eq!(seen, (1004..1020).collect::<Vec<_>>());
        // a record whose check is wrong is no record
        let mut bad = record(1010, 1);
        bad[100] ^= 0x40;
        ring.write(&bad).unwrap();
        assert!(ring.read(1010).unwrap().is_none());
        let mut seen = Vec::new();
        ring.for_each(1008, 1013, |r| seen.push(time_of(r)))
            .unwrap();
        assert_eq!(seen, [1008, 1009, 1011, 1012]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Every record of `ring`, by slot.
    fn held(ring: &Ring) -> Vec<(u32, u64, u32)> {
        (0..ring.capacity())
            .filter_map(|slot| {
                let b = ring.read_slot(slot).unwrap();
                (time_of(&b) != 0).then(|| (slot, time_of(&b), Record::decode(&b).seq))
            })
            .collect()
    }

    #[test]
    fn a_shorter_span_keeps_the_newest_records_and_a_longer_one_keeps_all() {
        let dir = dir("resize");
        let path = dir.join(FILE_NAME);
        let (ring, _) = Ring::open(&path, 600, 1_800_000_000).unwrap();
        // 400 seconds, of which two are missing
        for second in 1_800_000_001..=1_800_000_400u64 {
            if second % 1000 != 250 && second % 1000 != 251 {
                ring.write(&record(second, second as u32)).unwrap();
            }
        }
        drop(ring);

        // shorter: the last 120 seconds up to the newest record
        let (ring, opened) = Ring::open(&path, 120, 1_800_000_500).unwrap();
        assert_eq!(
            opened,
            Opened::Resized {
                from: 600,
                kept: 120
            }
        );
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 4096 + 120 * 384);
        assert_eq!(ring.capacity(), 120);
        assert_eq!(
            ring.created().unwrap(),
            1_800_000_000,
            "the ring's, not the resize's"
        );
        assert!(!Ring::resize_path(&path).exists());
        let mut expected: Vec<(u32, u64, u32)> = (1_800_000_281..=1_800_000_400u64)
            .map(|t| ((t % 120) as u32, t, t as u32))
            .collect();
        expected.sort();
        assert_eq!(held(&ring), expected);
        assert!(
            ring.read(1_800_000_280).unwrap().is_none(),
            "older than the span"
        );
        assert_eq!(
            Record::decode(&ring.read(1_800_000_281).unwrap().unwrap()).seq,
            1_800_000_281u64 as u32
        );
        // the ring goes on
        ring.write(&record(1_800_000_401, 9)).unwrap();
        assert!(
            ring.read(1_800_000_281).unwrap().is_none(),
            "its slot holds 401 now"
        );
        drop(ring);
        // opened again with the same span: as it is
        let (ring, opened) = Ring::open(&path, 120, 1_800_000_600).unwrap();
        assert_eq!(opened, Opened::Existing);
        drop(ring);

        // longer: everything is kept, each record in its new slot
        let (ring, opened) = Ring::open(&path, 3600, 1_800_000_700).unwrap();
        assert_eq!(
            opened,
            Opened::Resized {
                from: 120,
                kept: 120
            }
        );
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 4096 + 3600 * 384);
        let mut expected: Vec<(u32, u64, u32)> = (1_800_000_282..=1_800_000_400u64)
            .map(|t| ((t % 3600) as u32, t, t as u32))
            .collect();
        expected.push(((1_800_000_401u64 % 3600) as u32, 1_800_000_401, 9));
        expected.sort();
        assert_eq!(held(&ring), expected);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_resize_skips_what_is_not_a_record_and_what_is_older_than_the_new_span() {
        let dir = dir("resize-bad");
        let path = dir.join(FILE_NAME);
        let (ring, _) = Ring::open(&path, 60, 7).unwrap();
        for second in 6000..6010u64 {
            ring.write(&record(second, second as u32)).unwrap();
        }
        // a wrong check
        let mut bad = record(6003, 1);
        bad[200] ^= 4;
        ring.write(&bad).unwrap();
        // a right check in the wrong slot (second 6100 lies in slot 40)
        ring.file
            .write_all_at(&record(6100, 2), ring.offset(5))
            .unwrap();
        // a record of long before, never overwritten (slot 30)
        ring.write(&record(1230, 3)).unwrap();
        drop(ring);

        // longer: the old record is within no span of the newest (6009)
        let (ring, opened) = Ring::open(&path, 600, 8).unwrap();
        assert_eq!(opened, Opened::Resized { from: 60, kept: 8 });
        let times: Vec<u64> = held(&ring).iter().map(|(_, time, _)| *time).collect();
        assert_eq!(times, [6000, 6001, 6002, 6004, 6006, 6007, 6008, 6009]);
        assert_eq!(ring.created().unwrap(), 7);
        drop(ring);

        // long enough for it: kept
        std::fs::remove_file(&path).unwrap();
        let (ring, _) = Ring::open(&path, 60, 7).unwrap();
        ring.write(&record(1230, 3)).unwrap();
        ring.write(&record(6009, 4)).unwrap();
        drop(ring);
        let (ring, opened) = Ring::open(&path, 6000, 8).unwrap();
        assert_eq!(opened, Opened::Resized { from: 60, kept: 2 });
        assert_eq!(held(&ring), [(9, 6009, 4), (1230, 1230, 3)]);
        drop(ring);

        // a ring without a record
        std::fs::remove_file(&path).unwrap();
        drop(Ring::open(&path, 60, 7).unwrap());
        let (ring, opened) = Ring::open(&path, 61, 8).unwrap();
        assert_eq!(opened, Opened::Resized { from: 60, kept: 0 });
        assert_eq!(held(&ring), []);
        assert_eq!(std::fs::read(&path).unwrap()[..HEADER_SIZE], header(61, 7));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_file_and_the_bytes_are_resized_alike() {
        let dir = dir("resize-same");
        let path = dir.join(FILE_NAME);
        let (ring, _) = Ring::open(&path, 2500, 11).unwrap();
        // more than one run of slots, over the wrap
        for second in 50_000..53_000u64 {
            if second % 7 != 0 {
                ring.write(&record(second, second as u32)).unwrap();
            }
        }
        drop(ring);
        let old = std::fs::read(&path).unwrap();
        for capacity in [60u32, 1024, 2499, 5000] {
            std::fs::write(&path, &old).unwrap();
            let (expected, kept) = resized(&old, capacity);
            let (_, opened) = Ring::open(&path, capacity, 12).unwrap();
            assert_eq!(opened, Opened::Resized { from: 2500, kept });
            assert!(
                std::fs::read(&path).unwrap() == expected,
                "capacity {capacity}"
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_left_by_a_resize_that_did_not_finish_is_removed() {
        let dir = dir("resize-left");
        let path = dir.join(FILE_NAME);
        let temporary = dir.join("health.ring.resize");
        assert_eq!(Ring::resize_path(&path), temporary);
        // the stop came before the rename: the old ring is whole
        let (ring, _) = Ring::open(&path, 600, 1).unwrap();
        ring.write(&record(5000, 1)).unwrap();
        drop(ring);
        std::fs::write(&temporary, b"half of a new ring").unwrap();
        let (ring, opened) = Ring::open(&path, 600, 2).unwrap();
        assert_eq!(opened, Opened::Existing);
        assert!(!temporary.exists());
        assert!(ring.read(5000).unwrap().is_some());
        drop(ring);
        // the same, and the span is still another: the resize is done again
        std::fs::write(&temporary, b"half of a new ring").unwrap();
        let (ring, opened) = Ring::open(&path, 120, 3).unwrap();
        assert_eq!(opened, Opened::Resized { from: 600, kept: 1 });
        assert!(!temporary.exists());
        assert!(ring.read(5000).unwrap().is_some());
        drop(ring);
        // no ring at all, only what was left
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&temporary, b"half of a new ring").unwrap();
        let (_, opened) = Ring::open(&path, 120, 4).unwrap();
        assert_eq!(opened, Opened::Created);
        assert!(!temporary.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn removing_takes_the_ring_and_what_a_resize_left_and_nothing_else() {
        let dir = dir("remove");
        let path = dir.join(FILE_NAME);
        assert!(!Ring::remove(&path).unwrap(), "nothing there");
        drop(Ring::open(&path, 60, 1).unwrap());
        std::fs::write(dir.join("health.ring.resize"), b"x").unwrap();
        std::fs::write(dir.join("health.ring.bad-5"), b"kept").unwrap();
        std::fs::write(dir.join("config"), b"kept").unwrap();
        assert!(Ring::remove(&path).unwrap());
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["config", "health.ring.bad-5"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
