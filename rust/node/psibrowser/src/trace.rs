//! A recording of a store's segments over time, for comparing compaction
//! policies off line (`src/bin/segment-sim.rs` replays one).
//!
//! Four times a second the recorder copies the segments' meta through the
//! engine's passive reader (no lock a writer takes) and writes down what
//! changed since the frame before: a segment whose freed bytes or state
//! moved, and the store's own counters. The file is binary and
//! little-endian, with fixed-size parts, so that a reader does no parsing:
//! it reads integers.
//!
//! ```text
//! file    = header frame*
//! header  = "PSISEGT1"            8   magic
//!           version: u32          4   1
//!           interval_ms: u32      4   the time between frames, as asked
//!           segment_bytes: u64    8   the size of a segment
//!           started_ms: u64       8   Unix time of the recording's start
//! frame   = time_ms: u64          8   Unix time
//!           segments: u32         4   segments in the file now
//!           changed: u32          4   entries that follow
//!           store_bytes: u64      8
//!           bytes_written: u64    8   total since the store was opened
//!           operations: u64       8   total since the store was opened
//!           reclaimable: u64      8
//!           reader_lag: u32       4   oldest read lock behind the recycle queue's end
//!           recycled: u32         4   emptied segments in the recycle queue
//!           sessions: u32         4
//!           flags: u32            4   1 compactor running, 2 cannot grow, 4 key frame
//!           entry*                    `changed` of them
//! entry   = index: u32            4   the segment's place in the file
//!           freed: u32            4   bytes freed in it
//!           state: u32            4   the engine's segment flags
//!           age: u64              8   the engine's virtual age
//! ```
//!
//! A key frame has every segment (so a reader can start there, and a torn
//! tail costs at most what follows the last one); there is one at the
//! start and then every [`KEY_EVERY`] frames. A frame that is cut short at
//! the end of the file is not a frame.

// Two programs are made of this file (the recorder's and the simulator's)
// and each uses a part of it.
#![allow(dead_code)]

use std::io::{self, Read, Write};

pub const MAGIC: &[u8; 8] = b"PSISEGT1";
pub const VERSION: u32 = 1;
/// A key frame every this many frames (a minute at four a second).
pub const KEY_EVERY: u32 = 240;

pub const FLAG_COMPACTOR_RUNNING: u32 = 1;
pub const FLAG_CANNOT_GROW: u32 = 2;
pub const FLAG_KEY_FRAME: u32 = 4;

/// The engine's segment flags (`segment_meta::segment_flags`).
pub const STATE_READ_ONLY: u32 = 1;
pub const STATE_ACTIVE: u32 = 4;
pub const STATE_PENDING: u32 = 8;
pub const STATE_FREE: u32 = 16;
pub const STATE_QUEUED: u32 = 32;

/// One segment's meta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Segment {
    pub freed: u32,
    pub state: u32,
    pub age: u64,
}

/// The store's own figures at a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Store {
    pub time_ms: u64,
    pub store_bytes: u64,
    pub bytes_written: u64,
    pub operations: u64,
    pub reclaimable: u64,
    pub reader_lag: u32,
    pub recycled: u32,
    pub sessions: u32,
    pub flags: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub interval_ms: u32,
    pub segment_bytes: u64,
    pub started_ms: u64,
}

/// Writes a recording.
pub struct Writer<W: Write> {
    out: W,
    before: Vec<Segment>,
    frames: u32,
}

impl<W: Write> Writer<W> {
    pub fn new(mut out: W, header: Header) -> io::Result<Writer<W>> {
        out.write_all(MAGIC)?;
        out.write_all(&VERSION.to_le_bytes())?;
        out.write_all(&header.interval_ms.to_le_bytes())?;
        out.write_all(&header.segment_bytes.to_le_bytes())?;
        out.write_all(&header.started_ms.to_le_bytes())?;
        Ok(Writer {
            out,
            before: Vec::new(),
            frames: 0,
        })
    }

    /// One frame: what of `segments` differs from the frame before (all of
    /// it, in a key frame).
    pub fn frame(&mut self, mut store: Store, segments: &[Segment]) -> io::Result<()> {
        let key = self.frames.is_multiple_of(KEY_EVERY);
        let changed: Vec<u32> = (0..segments.len() as u32)
            .filter(|&i| {
                let now = &segments[i as usize];
                // The age alone is not a change: it moves with every write.
                key || self
                    .before
                    .get(i as usize)
                    .is_none_or(|b| b.freed != now.freed || b.state != now.state)
            })
            .collect();
        store.flags = (store.flags & !FLAG_KEY_FRAME) | if key { FLAG_KEY_FRAME } else { 0 };
        let mut frame = Vec::with_capacity(64 + changed.len() * 20);
        frame.extend_from_slice(&store.time_ms.to_le_bytes());
        frame.extend_from_slice(&(segments.len() as u32).to_le_bytes());
        frame.extend_from_slice(&(changed.len() as u32).to_le_bytes());
        for value in [
            store.store_bytes,
            store.bytes_written,
            store.operations,
            store.reclaimable,
        ] {
            frame.extend_from_slice(&value.to_le_bytes());
        }
        for value in [
            store.reader_lag,
            store.recycled,
            store.sessions,
            store.flags,
        ] {
            frame.extend_from_slice(&value.to_le_bytes());
        }
        for index in changed {
            let segment = &segments[index as usize];
            frame.extend_from_slice(&index.to_le_bytes());
            frame.extend_from_slice(&segment.freed.to_le_bytes());
            frame.extend_from_slice(&segment.state.to_le_bytes());
            frame.extend_from_slice(&segment.age.to_le_bytes());
        }
        // One write a frame: a frame is whole in the file or (at a crash)
        // cut short at its end, never interleaved.
        self.out.write_all(&frame)?;
        self.before.clear();
        self.before.extend_from_slice(segments);
        self.frames += 1;
        Ok(())
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

/// Reads a recording, a frame at a time.
pub struct Reader<R: Read> {
    input: R,
    pub header: Header,
    /// Every segment as of the last frame read.
    pub segments: Vec<Segment>,
    /// The places of the segments the last frame changed.
    pub changed: Vec<u32>,
}

fn exact<R: Read, const N: usize>(input: &mut R) -> io::Result<Option<[u8; N]>> {
    let mut bytes = [0u8; N];
    let mut have = 0;
    while have < N {
        match input.read(&mut bytes[have..])? {
            0 => return Ok(None),
            n => have += n,
        }
    }
    Ok(Some(bytes))
}

impl<R: Read> Reader<R> {
    pub fn new(mut input: R) -> io::Result<Reader<R>> {
        let bad = |what: &str| io::Error::new(io::ErrorKind::InvalidData, what.to_string());
        let head: [u8; 32] =
            exact(&mut input)?.ok_or_else(|| bad("not a segment recording: too short"))?;
        if &head[..8] != MAGIC {
            return Err(bad("not a segment recording"));
        }
        let u32_at =
            |at: usize| u32::from_le_bytes(head[at..at + 4].try_into().expect("four bytes"));
        let u64_at =
            |at: usize| u64::from_le_bytes(head[at..at + 8].try_into().expect("eight bytes"));
        if u32_at(8) != VERSION {
            return Err(bad("a segment recording of another version"));
        }
        let header = Header {
            interval_ms: u32_at(12),
            segment_bytes: u64_at(16),
            started_ms: u64_at(24),
        };
        Ok(Reader {
            input,
            header,
            segments: Vec::new(),
            changed: Vec::new(),
        })
    }

    /// The next frame's store figures; `None` at the end (a frame cut
    /// short there is the end too).
    pub fn next_frame(&mut self) -> io::Result<Option<Store>> {
        let Some(fixed) = exact::<_, 64>(&mut self.input)? else {
            return Ok(None);
        };
        let u32_at =
            |at: usize| u32::from_le_bytes(fixed[at..at + 4].try_into().expect("four bytes"));
        let u64_at =
            |at: usize| u64::from_le_bytes(fixed[at..at + 8].try_into().expect("eight bytes"));
        let (count, changed) = (u32_at(8) as usize, u32_at(12) as usize);
        let store = Store {
            time_ms: u64_at(0),
            store_bytes: u64_at(16),
            bytes_written: u64_at(24),
            operations: u64_at(32),
            reclaimable: u64_at(40),
            reader_lag: u32_at(48),
            recycled: u32_at(52),
            sessions: u32_at(56),
            flags: u32_at(60),
        };
        let mut entries = vec![0u8; changed * 20];
        let mut have = 0;
        while have < entries.len() {
            match self.input.read(&mut entries[have..])? {
                0 => return Ok(None),
                n => have += n,
            }
        }
        self.segments.resize(count, Segment::default());
        self.changed.clear();
        for entry in entries.as_chunks::<20>().0 {
            let index = u32::from_le_bytes(entry[0..4].try_into().expect("four bytes"));
            let Some(segment) = self.segments.get_mut(index as usize) else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "an entry for a segment the frame does not have",
                ));
            };
            *segment = Segment {
                freed: u32::from_le_bytes(entry[4..8].try_into().expect("four bytes")),
                state: u32::from_le_bytes(entry[8..12].try_into().expect("four bytes")),
                age: u64::from_le_bytes(entry[12..20].try_into().expect("eight bytes")),
            };
            self.changed.push(index);
        }
        Ok(Some(store))
    }
}

/// How often the recorder looks: four times a second.
pub const INTERVAL: std::time::Duration = std::time::Duration::from_millis(250);

/// Records the store behind `reader` to `path` until the store is gone
/// (the node stopped), on a thread of its own. A frame is one passive read
/// of the store's header; nothing is asked of the node.
pub fn record(
    reader: psinode_storage::HealthReader,
    path: &std::path::Path,
) -> io::Result<std::thread::JoinHandle<()>> {
    use std::time::{Instant, SystemTime, UNIX_EPOCH};
    let now_ms = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    };
    let file = std::fs::File::create(path)?;
    // The engine's segment size (`sal::SEGMENT_SIZE`).
    let header = Header {
        interval_ms: INTERVAL.as_millis() as u32,
        segment_bytes: 32 << 20,
        started_ms: now_ms(),
    };
    let mut writer = Writer::new(io::BufWriter::new(file), header)?;
    std::thread::Builder::new()
        .name("psibrowser-segment-recorder".to_string())
        .spawn(move || {
            let mut meta: Vec<psinode_storage::SegmentHealth> = Vec::new();
            let mut segments: Vec<Segment> = Vec::new();
            let mut due = Instant::now();
            let mut frames = 0u32;
            while let Some(health) = reader.sample() {
                meta.resize(health.segment_count as usize, Default::default());
                let Some(read) = reader.segments(&mut meta) else {
                    break;
                };
                segments.clear();
                segments.extend(meta[..read].iter().map(|m| Segment {
                    freed: m.freed,
                    state: m.flags,
                    age: m.vage,
                }));
                let store = Store {
                    time_ms: now_ms(),
                    store_bytes: health.store_bytes,
                    bytes_written: health.bytes_written,
                    operations: health.operations.iter().sum(),
                    reclaimable: health.reclaimable_bytes,
                    reader_lag: health.oldest_reader_lag,
                    recycled: health.recycled_queue_depth,
                    sessions: health.sessions,
                    flags: if health.compactor_running {
                        FLAG_COMPACTOR_RUNNING
                    } else {
                        0
                    } | if health.cannot_grow {
                        FLAG_CANNOT_GROW
                    } else {
                        0
                    },
                };
                if writer.frame(store, &segments).is_err() {
                    break;
                }
                frames += 1;
                // To the file every second: a recording that is cut off loses
                // at most that.
                if frames.is_multiple_of(4) && writer.flush().is_err() {
                    break;
                }
                due += INTERVAL;
                match due.checked_duration_since(Instant::now()) {
                    Some(wait) => std::thread::sleep(wait),
                    // Behind (the machine slept): the next frame is from now.
                    None => due = Instant::now(),
                }
            }
            let _ = writer.flush();
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segment(freed: u32, state: u32) -> Segment {
        Segment {
            freed,
            state,
            age: 7,
        }
    }

    #[test]
    fn a_recording_reads_back_and_holds_only_what_changed() {
        let header = Header {
            interval_ms: 250,
            segment_bytes: 32 << 20,
            started_ms: 1000,
        };
        let mut file = Vec::new();
        let mut writer = Writer::new(&mut file, header).unwrap();
        let mut now = vec![
            segment(0, STATE_ACTIVE),
            segment(10, STATE_READ_ONLY),
            segment(0, STATE_FREE),
        ];
        let store = |time_ms| Store {
            time_ms,
            store_bytes: 3 << 25,
            bytes_written: time_ms * 2,
            flags: FLAG_COMPACTOR_RUNNING,
            ..Default::default()
        };
        writer.frame(store(1000), &now).unwrap();
        let first = file_len(&writer);
        // Nothing changed: a frame of its fixed part only.
        writer.frame(store(1250), &now).unwrap();
        assert_eq!(file_len(&writer) - first, 64);
        // One segment's freed bytes, a new segment, and an age alone.
        now[1].freed = 500;
        now[0].age = 99;
        now.push(segment(0, STATE_ACTIVE));
        writer.frame(store(1500), &now).unwrap();
        assert_eq!(file_len(&writer) - first, 64 + 64 + 2 * 20);
        drop(writer);

        let mut reader = Reader::new(file.as_slice()).unwrap();
        assert_eq!(reader.header, header);
        let frame = reader.next_frame().unwrap().unwrap();
        assert_eq!(
            (frame.time_ms, frame.flags),
            (1000, FLAG_COMPACTOR_RUNNING | FLAG_KEY_FRAME)
        );
        assert_eq!(reader.changed, [0, 1, 2]);
        assert_eq!(reader.segments[1], segment(10, STATE_READ_ONLY));
        let frame = reader.next_frame().unwrap().unwrap();
        assert_eq!(
            (frame.time_ms, frame.flags, frame.bytes_written),
            (1250, FLAG_COMPACTOR_RUNNING, 2500)
        );
        assert!(reader.changed.is_empty());
        reader.next_frame().unwrap().unwrap();
        assert_eq!(reader.changed, [1, 3]);
        assert_eq!(reader.segments.len(), 4);
        assert_eq!(reader.segments[1].freed, 500);
        assert_eq!(
            reader.segments[0].age, 7,
            "an age that moved alone is not written"
        );
        assert!(reader.next_frame().unwrap().is_none());

        // A frame cut short at the end is not a frame; what came before is.
        let mut reader = Reader::new(&file[..file.len() - 5]).unwrap();
        assert!(reader.next_frame().unwrap().is_some());
        assert!(reader.next_frame().unwrap().is_some());
        assert!(reader.next_frame().unwrap().is_none());
        assert!(Reader::new(&b"PSISEGT2xxxxxxxxxxxxxxxxxxxxxxxxxxxx"[..]).is_err());
    }

    fn file_len(writer: &Writer<&mut Vec<u8>>) -> usize {
        writer.out.len()
    }

    #[test]
    fn a_key_frame_comes_round() {
        let mut file = Vec::new();
        let mut writer = Writer::new(
            &mut file,
            Header {
                interval_ms: 250,
                segment_bytes: 1,
                started_ms: 0,
            },
        )
        .unwrap();
        let segments = [segment(1, STATE_READ_ONLY), segment(2, STATE_READ_ONLY)];
        for frame in 0..=KEY_EVERY {
            writer
                .frame(
                    Store {
                        time_ms: u64::from(frame),
                        ..Default::default()
                    },
                    &segments,
                )
                .unwrap();
        }
        drop(writer);
        let mut reader = Reader::new(file.as_slice()).unwrap();
        let mut keys = Vec::new();
        let mut frames = 0;
        while let Some(store) = reader.next_frame().unwrap() {
            if store.flags & FLAG_KEY_FRAME != 0 {
                assert_eq!(reader.changed.len(), 2, "a key frame has every segment");
                keys.push(frames);
            }
            frames += 1;
        }
        assert_eq!(keys, [0, KEY_EVERY]);
    }
}
