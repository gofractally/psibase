//! A recording of a store's segments over time, for comparing compaction
//! policies off line (`src/bin/segment-sim.rs` replays one).
//!
//! Four times a second the recorder copies the segments' meta through the
//! engine's passive reader (no lock a writer takes) and writes down what
//! changed since the frame before: a segment whose freed bytes, state or
//! age moved, a segment that was read, and the store's own counters. The file is
//! binary and little-endian, with fixed-size parts, so that a reader does no
//! parsing: it reads integers.
//!
//! ```text
//! file    = header frame*
//! header  = "PSISEGT1"            8   magic
//!           version: u32          4   3 (1 and 2: see below)
//!           interval_ms: u32      4   the time between frames, as asked
//!           segment_bytes: u64    8   the size of a segment
//!           started_ms: u64       8   Unix time of the recording's start
//! frame   = time_ms: u64          8   Unix time
//!           segments: u32         4   segments in the file now
//!           changed: u32          4   entries that follow
//!           store_bytes: u64      8
//!           bytes_written: u64    8   bytes synced, total since the store was opened
//!           operations: u64       8   total since the store was opened
//!           reclaimable: u64      8
//!           reader_lag: u32       4   oldest read lock behind the recycle queue's end
//!           recycled: u32         4   emptied segments in the recycle queue
//!           sessions: u32         4
//!           flags: u32            4   1 compactor running, 2 cannot grow, 4 key frame,
//!                                     8 user_read_bytes is not counted (see below)
//!           heated: u32           4   heat entries that follow the entries
//!           read_sessions: u32    4   sessions by what they were started for
//!           write_sessions: u32   4
//!           background_sessions: u32  4
//!           user_read_bytes: u64  8   these thirteen: totals since the store was opened
//!           user_write_bytes: u64 8
//!           allocated_bytes: u64  8   the advance of the allocation positions, all sessions
//!           background_allocated_bytes: u64  8   the background sessions' part of it
//!           sync_padding_bytes: u64  8  what syncs left unused of that advance
//!           compactor_bytes_copied: u64  8
//!           promoted_bytes: u64   8   moved by the read cache (total since the store was made)
//!           promoted_to_cold_bytes: u64  8  of them, into a segment that is not pinned
//!           read_samples: u64     8   reads that won the read cache's draw
//!           hot_reads: u64        8   estimated reads of objects in pinned segments
//!           hot_read_bytes: u64   8
//!           cold_reads: u64       8   and in the others
//!           cold_read_bytes: u64  8
//!           cache_difficulty: u64 8   the read cache's difficulty now
//!           entry*                    `changed` of them
//!           heat*                     `heated` of them
//! entry   = index: u32            4   the segment's place in the file
//!           freed: u32            4   bytes freed in it
//!           state: u32            4   the engine's segment flags
//!           age: u64              8   the engine's virtual age
//! heat    = index: u32            4   the segment's place in the file
//!           reads: f64            8   estimated reads of its objects since the store was opened
//! ```
//!
//! A key frame has every segment, and the reads of every segment that has
//! any (so a reader can start there, and a torn tail costs at most what
//! follows the last one); there is one at the start and then every
//! [`KEY_EVERY`] frames. A frame that is cut short at the end of the file is
//! not a frame. The entries of a frame, and its heat entries, are in the
//! order of their segments. A frame that cannot be one (more segments than a
//! store can have, an entry for a segment the frame does not have, entries
//! out of order or two for one segment) is refused: the file is not a
//! recording, or is damaged.
//!
//! The counters are the engine's (`sal::session_io`): totals, of which two
//! frames give a rate. An engine can be built without the count of the bytes
//! users read (its feature `user-read-bytes` off): its `user_read_bytes` is
//! then 0 and says nothing, and the frames of a recording of such a store
//! have flag 8, so that the 0 is not taken for "nothing was read". The reads are estimates from the reads the read cache
//! samples, and are of a segment's number: a segment that was emptied and
//! given out again keeps counting from where it was.
//!
//! Version 1 had no `heated` and nothing after `flags` in a frame's fixed
//! part, and no heat entries. Version 2 (of one commit, 65b27433f9, and of no
//! recording that was kept) had no `promoted_to_cold_bytes`: a fixed part of
//! 184 bytes. Both are still read: what they lack reads as 0.

// Two programs are made of this file (the recorder's and the simulator's)
// and each uses a part of it.
#![allow(dead_code)]

use std::io::{self, Read, Write};

pub const MAGIC: &[u8; 8] = b"PSISEGT1";
pub const VERSION: u32 = 3;
/// A key frame every this many frames (a minute at four a second).
pub const KEY_EVERY: u32 = 240;

/// The fixed part of a frame in a recording of version 1, of version 2, and
/// of this one.
const FIXED_V1: usize = 64;
const FIXED_V2: usize = 184;
const FIXED: usize = 192;
const ENTRY: usize = 20;
const HEAT: usize = 12;

/// The most segments a store can have (the engine's
/// `sal::config::MAX_SEGMENT_COUNT`: 32 TiB of segments of 32 MiB). A frame
/// that says it has more is not read: its count is what the reader makes
/// room by.
pub const MOST_SEGMENTS: usize = 1 << 20;

pub const FLAG_COMPACTOR_RUNNING: u32 = 1;
pub const FLAG_CANNOT_GROW: u32 = 2;
pub const FLAG_KEY_FRAME: u32 = 4;
/// The engine that was recorded does not count `user_read_bytes`.
pub const FLAG_USER_READ_NOT_COUNTED: u32 = 8;

/// The engine's segment flags (`segment_meta::segment_flags`).
pub const STATE_READ_ONLY: u32 = 1;
pub const STATE_PINNED: u32 = 2;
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
    pub read_sessions: u32,
    pub write_sessions: u32,
    pub background_sessions: u32,
    pub io: Io,
}

/// The engine's I/O counters at a frame (`sal::StoreHealth`: `io`,
/// `sync_padding_bytes`, `compactor_bytes_copied`, `read_cache.promoted_bytes`
/// and `.promoted_to_cold_bytes`, `cache_difficulty`), in the order they are
/// in a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Io {
    pub user_read_bytes: u64,
    pub user_write_bytes: u64,
    pub allocated_bytes: u64,
    pub background_allocated_bytes: u64,
    pub sync_padding_bytes: u64,
    pub compactor_bytes_copied: u64,
    pub promoted_bytes: u64,
    /// Of `promoted_bytes`: moved into a segment that is not pinned.
    pub promoted_to_cold_bytes: u64,
    pub read_samples: u64,
    pub hot_reads: u64,
    pub hot_read_bytes: u64,
    pub cold_reads: u64,
    pub cold_read_bytes: u64,
    pub cache_difficulty: u64,
}

impl Io {
    const WORDS: usize = 14;

    fn words(&self) -> [u64; Io::WORDS] {
        [
            self.user_read_bytes,
            self.user_write_bytes,
            self.allocated_bytes,
            self.background_allocated_bytes,
            self.sync_padding_bytes,
            self.compactor_bytes_copied,
            self.promoted_bytes,
            self.promoted_to_cold_bytes,
            self.read_samples,
            self.hot_reads,
            self.hot_read_bytes,
            self.cold_reads,
            self.cold_read_bytes,
            self.cache_difficulty,
        ]
    }

    fn from_words(w: [u64; Io::WORDS]) -> Io {
        Io {
            user_read_bytes: w[0],
            user_write_bytes: w[1],
            allocated_bytes: w[2],
            background_allocated_bytes: w[3],
            sync_padding_bytes: w[4],
            compactor_bytes_copied: w[5],
            promoted_bytes: w[6],
            promoted_to_cold_bytes: w[7],
            read_samples: w[8],
            hot_reads: w[9],
            hot_read_bytes: w[10],
            cold_reads: w[11],
            cold_read_bytes: w[12],
            cache_difficulty: w[13],
        }
    }
}

/// Where the counters begin in a frame, and the place among them of the one
/// version 2 did not have (`promoted_to_cold_bytes`).
const IO_AT: usize = FIXED_V1 + 16;
const WORD_NOT_IN_V2: usize = 7;

const _: () = assert!(FIXED == IO_AT + Io::WORDS * 8);
const _: () = assert!(FIXED_V2 == IO_AT + (Io::WORDS - 1) * 8);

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
    reads_before: Vec<f64>,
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
            reads_before: Vec::new(),
            frames: 0,
        })
    }

    /// One frame: what of `segments` and of their `reads` (a value for each
    /// segment; a segment without one has none) differs from the frame
    /// before, or all of it, in a key frame.
    pub fn frame(
        &mut self,
        mut store: Store,
        segments: &[Segment],
        reads: &[f64],
    ) -> io::Result<()> {
        let key = self.frames.is_multiple_of(KEY_EVERY);
        let changed: Vec<u32> = (0..segments.len() as u32)
            .filter(|&i| {
                let now = &segments[i as usize];
                // (The engine sets the age when it seals the segment and
                // takes it away when the segment is taken again: a sampler
                // that read the age before the sealing and the state after
                // has the true age in its next frame, a change of its own.)
                key || self.before.get(i as usize).is_none_or(|b| {
                    b.freed != now.freed || b.state != now.state || b.age != now.age
                })
            })
            .collect();
        let read_of = |reads: &[f64], i: usize| reads.get(i).copied().unwrap_or(0.0);
        let heated: Vec<u32> = (0..segments.len() as u32)
            .filter(|&i| {
                let now = read_of(reads, i as usize);
                if key {
                    now != 0.0
                } else {
                    now != read_of(&self.reads_before, i as usize)
                }
            })
            .collect();
        store.flags = (store.flags & !FLAG_KEY_FRAME) | if key { FLAG_KEY_FRAME } else { 0 };
        let mut frame = Vec::with_capacity(FIXED + changed.len() * ENTRY + heated.len() * HEAT);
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
            heated.len() as u32,
            store.read_sessions,
            store.write_sessions,
            store.background_sessions,
        ] {
            frame.extend_from_slice(&value.to_le_bytes());
        }
        for value in store.io.words() {
            frame.extend_from_slice(&value.to_le_bytes());
        }
        debug_assert_eq!(frame.len(), FIXED);
        for index in changed {
            let segment = &segments[index as usize];
            frame.extend_from_slice(&index.to_le_bytes());
            frame.extend_from_slice(&segment.freed.to_le_bytes());
            frame.extend_from_slice(&segment.state.to_le_bytes());
            frame.extend_from_slice(&segment.age.to_le_bytes());
        }
        for index in heated {
            frame.extend_from_slice(&index.to_le_bytes());
            frame.extend_from_slice(&read_of(reads, index as usize).to_le_bytes());
        }
        // One write a frame: a frame is whole in the file or (at a crash)
        // cut short at its end, never interleaved.
        self.out.write_all(&frame)?;
        self.before.clear();
        self.before.extend_from_slice(segments);
        self.reads_before.clear();
        self.reads_before
            .extend((0..segments.len()).map(|i| read_of(reads, i)));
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
    /// The recording's version (1 to [`VERSION`]).
    pub version: u32,
    /// Every segment as of the last frame read.
    pub segments: Vec<Segment>,
    /// The places of the segments the last frame changed.
    pub changed: Vec<u32>,
    /// Every segment's estimated reads since the store was opened, as of the
    /// last frame read (all 0 in a recording of version 1).
    pub reads: Vec<f64>,
}

/// `N` bytes, or `None` where the input ends before them.
fn exact<R: Read, const N: usize>(input: &mut R) -> io::Result<Option<[u8; N]>> {
    let mut bytes = [0u8; N];
    Ok(filled(input, &mut bytes)?.then_some(bytes))
}

/// Fills `bytes`; false where the input ends first.
fn filled<R: Read>(input: &mut R, bytes: &mut [u8]) -> io::Result<bool> {
    let mut have = 0;
    while have < bytes.len() {
        match input.read(&mut bytes[have..]) {
            Ok(0) => return Ok(false),
            Ok(n) => have += n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(true)
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"))
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().expect("eight bytes"))
}

impl<R: Read> Reader<R> {
    pub fn new(mut input: R) -> io::Result<Reader<R>> {
        let bad = |what: &str| io::Error::new(io::ErrorKind::InvalidData, what.to_string());
        let head: [u8; 32] =
            exact(&mut input)?.ok_or_else(|| bad("not a segment recording: too short"))?;
        if &head[..8] != MAGIC {
            return Err(bad("not a segment recording"));
        }
        let version = u32_at(&head, 8);
        if !(1..=VERSION).contains(&version) {
            return Err(bad("a segment recording of another version"));
        }
        let header = Header {
            interval_ms: u32_at(&head, 12),
            segment_bytes: u64_at(&head, 16),
            started_ms: u64_at(&head, 24),
        };
        Ok(Reader {
            input,
            header,
            version,
            segments: Vec::new(),
            changed: Vec::new(),
            reads: Vec::new(),
        })
    }

    /// The next frame's store figures; `None` at the end (a frame cut
    /// short there is the end too).
    pub fn next_frame(&mut self) -> io::Result<Option<Store>> {
        let mut fixed = [0u8; FIXED];
        let size = match self.version {
            1 => FIXED_V1,
            2 => FIXED_V2,
            _ => FIXED,
        };
        // (what a frame of an earlier version does not have stays 0)
        if !filled(&mut self.input, &mut fixed[..size])? {
            return Ok(None);
        }
        let (count, changed) = (u32_at(&fixed, 8) as usize, u32_at(&fixed, 12) as usize);
        let heated = u32_at(&fixed, 64) as usize;
        let mut io_words = [0u64; Io::WORDS];
        let mut at = IO_AT;
        for (index, word) in io_words.iter_mut().enumerate() {
            if self.version == 2 && index == WORD_NOT_IN_V2 {
                continue;
            }
            *word = u64_at(&fixed, at);
            at += 8;
        }
        let store = Store {
            time_ms: u64_at(&fixed, 0),
            store_bytes: u64_at(&fixed, 16),
            bytes_written: u64_at(&fixed, 24),
            operations: u64_at(&fixed, 32),
            reclaimable: u64_at(&fixed, 40),
            reader_lag: u32_at(&fixed, 48),
            recycled: u32_at(&fixed, 52),
            sessions: u32_at(&fixed, 56),
            flags: u32_at(&fixed, 60),
            read_sessions: u32_at(&fixed, 68),
            write_sessions: u32_at(&fixed, 72),
            background_sessions: u32_at(&fixed, 76),
            io: Io::from_words(io_words),
        };
        let outside = || {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "an entry for a segment the frame does not have",
            )
        };
        // Before room is made by what the frame says of itself.
        if count > MOST_SEGMENTS {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "a frame with more segments than a store can have",
            ));
        }
        // A segment has at most one entry of each kind in a frame (and the
        // entries are in the segments' order: checked as they are taken).
        if changed > count || heated > count {
            return Err(outside());
        }
        let disorder = || {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "a frame's entries out of order, or two for one segment",
            )
        };
        let mut entries = vec![0u8; changed * ENTRY + heated * HEAT];
        if !filled(&mut self.input, &mut entries)? {
            return Ok(None);
        }
        let (entries, heats) = entries.split_at(changed * ENTRY);
        // Checked before anything of the frame is taken: a frame that is
        // refused leaves the reader as the frame before left it.
        for (entries, size) in [(entries, ENTRY), (heats, HEAT)] {
            let mut next = 0u64;
            for entry in entries.chunks_exact(size) {
                let index = u64::from(u32_at(entry, 0));
                if index >= count as u64 {
                    return Err(outside());
                }
                if index < next {
                    return Err(disorder());
                }
                next = index + 1;
            }
        }
        self.segments.resize(count, Segment::default());
        self.reads.resize(count, 0.0);
        if store.flags & FLAG_KEY_FRAME != 0 {
            // A key frame says every segment that has reads.
            self.reads.fill(0.0);
        }
        self.changed.clear();
        for entry in entries.as_chunks::<ENTRY>().0 {
            let index = u32_at(entry, 0);
            self.segments[index as usize] = Segment {
                freed: u32_at(entry, 4),
                state: u32_at(entry, 8),
                age: u64_at(entry, 12),
            };
            self.changed.push(index);
        }
        for heat in heats.as_chunks::<HEAT>().0 {
            self.reads[u32_at(heat, 0) as usize] = f64::from_bits(u64_at(heat, 4));
        }
        Ok(Some(store))
    }
}

/// How often the recorder looks: four times a second.
pub const INTERVAL: std::time::Duration = std::time::Duration::from_millis(250);

/// A frame's store figures from the engine's.
pub fn store_of(health: &psinode_storage::StoreHealth, time_ms: u64) -> Store {
    store_from(health, time_ms, psinode_storage::USER_READ_BYTES_COUNTED)
}

/// [`store_of`], of an engine that counts the bytes users read or does not.
fn store_from(health: &psinode_storage::StoreHealth, time_ms: u64, read_counted: bool) -> Store {
    let mut flags = 0;
    if !read_counted {
        flags |= FLAG_USER_READ_NOT_COUNTED;
    }
    if health.compactor_running {
        flags |= FLAG_COMPACTOR_RUNNING;
    }
    if health.cannot_grow {
        flags |= FLAG_CANNOT_GROW;
    }
    Store {
        time_ms,
        store_bytes: health.store_bytes,
        bytes_written: health.bytes_written,
        operations: health.operations.iter().sum(),
        reclaimable: health.reclaimable_bytes,
        reader_lag: health.oldest_reader_lag,
        recycled: health.recycled_queue_depth,
        sessions: health.sessions,
        flags,
        read_sessions: health.read_sessions,
        write_sessions: health.write_sessions,
        background_sessions: health.background_sessions,
        io: Io {
            user_read_bytes: health.io.user_read_bytes,
            user_write_bytes: health.io.user_write_bytes,
            allocated_bytes: health.io.allocated_bytes,
            background_allocated_bytes: health.io.background_allocated_bytes,
            sync_padding_bytes: health.sync_padding_bytes,
            compactor_bytes_copied: health.compactor_bytes_copied,
            promoted_bytes: health.read_cache.promoted_bytes,
            promoted_to_cold_bytes: health.read_cache.promoted_to_cold_bytes,
            read_samples: health.io.read_samples,
            hot_reads: health.io.hot_reads,
            hot_read_bytes: health.io.hot_read_bytes,
            cold_reads: health.io.cold_reads,
            cold_read_bytes: health.io.cold_read_bytes,
            cache_difficulty: health.cache_difficulty,
        },
    }
}

/// The first line of the file of the sessions' own counters (see
/// [`sessions_path`]): its format's name and number, and the words of a line.
pub const SESSIONS_HEADER: &str = "# psibrowser sessions 1: time_ms number kind \
user_read_bytes user_write_bytes allocated_bytes background_allocated_bytes\n\
# and, when the store's count of syncs moved: time_ms syncs count sync_padding_bytes";

/// Where the sessions' own counters of the recording at `path` go: beside
/// it, its name with `.sessions` added. Text, a line for a session number
/// at a frame; the store's frame has only their sums.
pub fn sessions_path(path: &std::path::Path) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".sessions");
    name.into()
}

/// What one frame adds to the sessions' file: a line for every session
/// number whose row is not what its last line said (a number that was never
/// in use has none). The counters are totals since the store was opened, of
/// every session that has had the number; the kind is what the number is in
/// use for now (`-`: free).
pub fn session_lines(
    time_ms: u64,
    rows: &[sal::SessionIoRow],
    last: &mut [sal::SessionIoRow],
    out: &mut String,
) {
    use std::fmt::Write;
    for (number, (row, last)) in rows.iter().zip(last.iter_mut()).enumerate() {
        if row == last {
            continue;
        }
        *last = *row;
        let kind = match row.kind {
            None => "-",
            Some(sal::SessionKind::Write) => "write",
            Some(sal::SessionKind::Read) => "read",
            Some(sal::SessionKind::Background) => "background",
        };
        let c = &row.counts;
        let _ = writeln!(
            out,
            "{time_ms} {number} {kind} {} {} {} {}",
            c.user_read_bytes, c.user_write_bytes, c.allocated_bytes, c.background_allocated_bytes
        );
    }
}

/// Session numbers the engine has (`sal::session_io::SESSION_CAP`).
const SESSION_NUMBERS: usize = 64;

/// Records the store behind `reader` to `path` until the store is gone
/// (the node stopped), on a thread of its own. A frame is one passive read
/// of the store's header and of the sessions' counters; nothing is asked of
/// the node. The sessions' own counters go beside it ([`sessions_path`]).
/// Both files are made anew. The thread ends with an error if it could not
/// write (a full disk): the recording then stops short of the store's end.
pub fn record(
    reader: psinode_storage::HealthReader,
    path: &std::path::Path,
) -> io::Result<std::thread::JoinHandle<io::Result<()>>> {
    use std::io::Write as _;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};
    let now_ms = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    };
    let file = std::fs::File::create(path)?;
    let mut sessions = io::BufWriter::new(std::fs::File::create(sessions_path(path))?);
    writeln!(sessions, "{SESSIONS_HEADER}")?;
    // The engine's segment size (`sal::SEGMENT_SIZE`).
    let header = Header {
        interval_ms: INTERVAL.as_millis() as u32,
        segment_bytes: 32 << 20,
        started_ms: now_ms(),
    };
    let mut writer = Writer::new(io::BufWriter::new(file), header)?;
    std::thread::Builder::new()
        .name("psibrowser-segment-recorder".to_string())
        .spawn(move || -> io::Result<()> {
            let mut meta: Vec<psinode_storage::SegmentHealth> = Vec::new();
            let mut segments: Vec<Segment> = Vec::new();
            let mut reads: Vec<f64> = Vec::new();
            let mut rows = [sal::SessionIoRow::default(); SESSION_NUMBERS];
            let mut said = rows;
            let mut lines = String::new();
            let mut syncs_said = 0u64;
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
                reads.clear();
                reads.resize(read, 0.0);
                reader.segment_reads(&mut reads);
                let time_ms = now_ms();
                writer.frame(store_of(&health, time_ms), &segments, &reads)?;
                let read = reader.session_io(&mut rows);
                lines.clear();
                session_lines(time_ms, &rows[..read], &mut said, &mut lines);
                // (the syncs of all sessions: the frame has what they left
                // unused, not how many they were)
                if health.syncs != syncs_said {
                    syncs_said = health.syncs;
                    lines.push_str(&format!(
                        "{time_ms} syncs {} {}\n",
                        health.syncs, health.sync_padding_bytes
                    ));
                }
                sessions.write_all(lines.as_bytes())?;
                frames += 1;
                // To the file every second: a recording that is cut off loses
                // at most that.
                if frames.is_multiple_of(4) {
                    writer.flush()?;
                    sessions.flush()?;
                }
                due += INTERVAL;
                match due.checked_duration_since(Instant::now()) {
                    Some(wait) => std::thread::sleep(wait),
                    // Behind (the machine slept): the next frame is from now.
                    None => due = Instant::now(),
                }
            }
            writer.flush()?;
            sessions.flush()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sessions_line_is_written_when_its_row_changed() {
        let mut rows = [sal::SessionIoRow::default(); 4];
        let mut said = rows;
        let mut out = String::new();
        // nothing in use, nothing counted: no line
        session_lines(1000, &rows, &mut said, &mut out);
        assert_eq!(out, "");
        rows[1].kind = Some(sal::SessionKind::Write);
        rows[1].counts.user_write_bytes = 7;
        rows[1].counts.allocated_bytes = 64;
        rows[3].kind = Some(sal::SessionKind::Background);
        rows[3].counts.allocated_bytes = 4096;
        rows[3].counts.background_allocated_bytes = 4096;
        session_lines(1250, &rows, &mut said, &mut out);
        assert_eq!(
            out,
            "1250 1 write 0 7 64 0\n1250 3 background 0 0 4096 4096\n"
        );
        // the same rows again: nothing; a row whose session ended (its
        // counters stay) and one that read: a line each
        out.clear();
        session_lines(1500, &rows, &mut said, &mut out);
        assert_eq!(out, "");
        rows[1].kind = None;
        rows[2].kind = Some(sal::SessionKind::Read);
        rows[2].counts.user_read_bytes = 9;
        session_lines(1750, &rows, &mut said, &mut out);
        assert_eq!(out, "1750 1 - 0 7 64 0\n1750 2 read 9 0 0 0\n");
        let header: Vec<&str> = SESSIONS_HEADER.lines().collect();
        assert_eq!(header.len(), 2);
        assert!(header.iter().all(|line| line.starts_with("# ")));
        assert_eq!(header[0].split_whitespace().count(), 4 + 7);
        assert!(header[1].ends_with("time_ms syncs count sync_padding_bytes"));
        assert_eq!(
            sessions_path(std::path::Path::new("/x/a.segments")),
            std::path::Path::new("/x/a.segments.sessions")
        );
    }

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
        // Every figure with a value of its own: one read at another's place
        // would show.
        let store = |time_ms| Store {
            time_ms,
            store_bytes: 3 << 25,
            bytes_written: time_ms * 2,
            operations: time_ms * 7,
            reclaimable: 11 << 20,
            reader_lag: 13,
            recycled: 17,
            sessions: 19,
            flags: FLAG_COMPACTOR_RUNNING,
            read_sessions: 2,
            write_sessions: 1,
            background_sessions: 3,
            io: Io {
                user_read_bytes: time_ms * 3,
                user_write_bytes: time_ms * 23,
                allocated_bytes: time_ms * 29,
                background_allocated_bytes: time_ms * 31,
                sync_padding_bytes: time_ms * 37,
                compactor_bytes_copied: time_ms * 41,
                promoted_bytes: time_ms * 43,
                promoted_to_cold_bytes: time_ms * 47,
                read_samples: time_ms * 53,
                hot_reads: time_ms * 59,
                hot_read_bytes: time_ms * 61,
                cold_reads: time_ms * 67,
                cold_read_bytes: time_ms * 5,
                cache_difficulty: u64::MAX - 7,
            },
        };
        writer.frame(store(1000), &now, &[]).unwrap();
        let first = file_len(&writer);
        // Nothing changed: a frame of its fixed part only.
        writer.frame(store(1250), &now, &[]).unwrap();
        assert_eq!(file_len(&writer) - first, FIXED);
        // One segment's freed bytes, a new segment, and an age alone.
        now[1].freed = 500;
        now[0].age = 99;
        now.push(segment(0, STATE_ACTIVE));
        writer.frame(store(1500), &now, &[]).unwrap();
        assert_eq!(file_len(&writer) - first, FIXED + FIXED + 3 * ENTRY);
        drop(writer);

        let mut reader = Reader::new(file.as_slice()).unwrap();
        assert_eq!((reader.header, reader.version), (header, VERSION));
        let frame = reader.next_frame().unwrap().unwrap();
        assert_eq!(
            (frame.time_ms, frame.flags),
            (1000, FLAG_COMPACTOR_RUNNING | FLAG_KEY_FRAME)
        );
        let said = Store {
            flags: frame.flags,
            ..store(1000)
        };
        assert_eq!(frame, said, "every figure of the store");
        assert_eq!(reader.changed, [0, 1, 2]);
        assert_eq!(reader.segments[1], segment(10, STATE_READ_ONLY));
        let frame = reader.next_frame().unwrap().unwrap();
        assert_eq!(
            (frame.time_ms, frame.flags, frame.bytes_written),
            (1250, FLAG_COMPACTOR_RUNNING, 2500)
        );
        assert_eq!(frame.io.user_read_bytes, 3750);
        assert!(reader.changed.is_empty());
        reader.next_frame().unwrap().unwrap();
        assert_eq!(reader.changed, [0, 1, 3]);
        assert_eq!(reader.segments.len(), 4);
        assert_eq!(reader.segments[1].freed, 500);
        assert_eq!(
            reader.segments[0].age, 99,
            "an age that moved alone is a change"
        );
        assert_eq!(reader.reads, [0.0; 4]);
        assert!(reader.next_frame().unwrap().is_none());

        // A frame cut short at the end is not a frame; what came before is.
        let mut reader = Reader::new(&file[..file.len() - 5]).unwrap();
        assert!(reader.next_frame().unwrap().is_some());
        assert!(reader.next_frame().unwrap().is_some());
        assert!(reader.next_frame().unwrap().is_none());
        assert_eq!(reader.segments.len(), 3, "as the last whole frame left it");
        assert!(Reader::new(&b"PSISEGT2xxxxxxxxxxxxxxxxxxxxxxxxxxxx"[..]).is_err());
        // A recording of a version this reader does not know, and a file
        // that ends within its header.
        for version in [0u32, VERSION + 1] {
            let mut other = file[..32].to_vec();
            other[8..12].copy_from_slice(&version.to_le_bytes());
            let refused = Reader::new(other.as_slice())
                .err()
                .expect("another version");
            assert_eq!(refused.kind(), io::ErrorKind::InvalidData);
        }
        assert!(Reader::new(&file[..31]).is_err());
    }

    #[test]
    fn the_stores_figures_are_the_engines_each_under_its_own_name() {
        let mut health = psinode_storage::StoreHealth::default();
        health.store_bytes = 101;
        health.bytes_written = 102;
        health.operations[0] = 100;
        health.operations[1] = 3;
        health.reclaimable_bytes = 104;
        health.oldest_reader_lag = 105;
        health.recycled_queue_depth = 106;
        health.sessions = 107;
        health.read_sessions = 108;
        health.write_sessions = 109;
        health.background_sessions = 110;
        health.io.user_read_bytes = 111;
        health.io.user_write_bytes = 112;
        health.io.allocated_bytes = 113;
        health.io.background_allocated_bytes = 114;
        health.sync_padding_bytes = 115;
        health.compactor_bytes_copied = 116;
        health.read_cache.promoted_bytes = 117;
        health.read_cache.promoted_to_cold_bytes = 118;
        health.io.read_samples = 119;
        health.io.hot_reads = 120;
        health.io.hot_read_bytes = 121;
        health.io.cold_reads = 122;
        health.io.cold_read_bytes = 123;
        health.cache_difficulty = 124;
        let said = Store {
            time_ms: 99,
            store_bytes: 101,
            bytes_written: 102,
            operations: 103,
            reclaimable: 104,
            reader_lag: 105,
            recycled: 106,
            sessions: 107,
            flags: 0,
            read_sessions: 108,
            write_sessions: 109,
            background_sessions: 110,
            io: Io {
                user_read_bytes: 111,
                user_write_bytes: 112,
                allocated_bytes: 113,
                background_allocated_bytes: 114,
                sync_padding_bytes: 115,
                compactor_bytes_copied: 116,
                promoted_bytes: 117,
                promoted_to_cold_bytes: 118,
                read_samples: 119,
                hot_reads: 120,
                hot_read_bytes: 121,
                cold_reads: 122,
                cold_read_bytes: 123,
                cache_difficulty: 124,
            },
        };
        assert_eq!(store_of(&health, 99), said);
        health.compactor_running = true;
        assert_eq!(store_of(&health, 99).flags, FLAG_COMPACTOR_RUNNING);
        health.cannot_grow = true;
        assert_eq!(
            store_of(&health, 99).flags,
            FLAG_COMPACTOR_RUNNING | FLAG_CANNOT_GROW
        );
        health.compactor_running = false;
        assert_eq!(store_of(&health, 99).flags, FLAG_CANNOT_GROW);
        // An engine built without the count of the bytes users read says so
        // in every frame; nothing else of the frame differs.
        assert!(psinode_storage::USER_READ_BYTES_COUNTED, "the tests' build");
        let uncounted = store_from(&health, 99, false);
        assert_eq!(
            uncounted.flags,
            FLAG_CANNOT_GROW | FLAG_USER_READ_NOT_COUNTED
        );
        assert_eq!(
            Store {
                flags: FLAG_CANNOT_GROW,
                ..uncounted
            },
            store_of(&health, 99)
        );
    }

    /// A recording's header and one frame as its bytes: the frame says it
    /// has `segments` segments, `changed` entries and `heated` heat entries,
    /// and `entries` follows its fixed part.
    fn one_frame(segments: u32, changed: u32, heated: u32, entries: &[u8]) -> Vec<u8> {
        let mut file = Vec::new();
        let header = Header {
            interval_ms: 250,
            segment_bytes: 1,
            started_ms: 0,
        };
        drop(Writer::new(&mut file, header).unwrap());
        let mut fixed = [0u8; FIXED];
        fixed[8..12].copy_from_slice(&segments.to_le_bytes());
        fixed[12..16].copy_from_slice(&changed.to_le_bytes());
        fixed[64..68].copy_from_slice(&heated.to_le_bytes());
        file.extend_from_slice(&fixed);
        file.extend_from_slice(entries);
        file
    }

    fn entry(index: u32) -> [u8; ENTRY] {
        let mut entry = [0u8; ENTRY];
        entry[..4].copy_from_slice(&index.to_le_bytes());
        entry[4..8].copy_from_slice(&77u32.to_le_bytes());
        entry
    }

    fn heat(index: u32) -> [u8; HEAT] {
        let mut heat = [0u8; HEAT];
        heat[..4].copy_from_slice(&index.to_le_bytes());
        heat[4..].copy_from_slice(&3.5f64.to_le_bytes());
        heat
    }

    #[test]
    fn a_frame_that_cannot_be_one_is_refused() {
        let refused = |file: Vec<u8>, what: &str| {
            let mut reader = Reader::new(file.as_slice()).unwrap();
            match reader.next_frame() {
                Err(error) => assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{what}"),
                Ok(frame) => panic!("{what}: read as {frame:?}"),
            }
        };
        // What is read: two segments, an entry and a heat entry for the
        // second.
        let mut both = entry(1).to_vec();
        both.extend_from_slice(&heat(1));
        let file = one_frame(2, 1, 1, &both);
        let mut reader = Reader::new(file.as_slice()).unwrap();
        reader.next_frame().unwrap().unwrap();
        assert_eq!(reader.segments[1].freed, 77);
        assert_eq!(reader.reads, [0.0, 3.5]);
        // An entry, or a heat entry, for a segment the frame does not have.
        refused(one_frame(2, 1, 0, &entry(2)), "an entry outside");
        refused(one_frame(2, 0, 1, &heat(2)), "a heat entry outside");
        refused(
            one_frame(2, 0, 1, &heat(u32::MAX)),
            "a heat entry far outside",
        );
        // More entries of a kind than segments: no segment has two.
        let two = [entry(0), entry(0)].concat();
        refused(one_frame(1, 2, 0, &two), "two entries for one segment");
        let two = [heat(0), heat(0)].concat();
        refused(one_frame(1, 0, 2, &two), "two heat entries for one segment");
        // Nor where there is room for two, nor out of the segments' order.
        let two = [entry(0), entry(0)].concat();
        refused(one_frame(2, 2, 0, &two), "two entries for the first of two");
        let two = [heat(1), heat(1)].concat();
        refused(one_frame(2, 0, 2, &two), "two heat entries for the second");
        let back = [entry(1), entry(0)].concat();
        refused(one_frame(2, 2, 0, &back), "entries out of order");
        let back = [heat(1), heat(0)].concat();
        refused(one_frame(2, 0, 2, &back), "heat entries out of order");
        // A frame that is refused for its last entry leaves nothing of its
        // first ones: the reader is as the frame before left it.
        let mut file = one_frame(2, 1, 1, &both);
        file.extend_from_slice(&one_frame(3, 2, 0, &[entry(2), entry(0)].concat())[32..]);
        let mut reader = Reader::new(file.as_slice()).unwrap();
        reader.next_frame().unwrap().unwrap();
        assert!(reader.next_frame().is_err());
        assert_eq!(reader.segments.len(), 2);
        assert_eq!(reader.changed, [1]);
        // More segments than a store can have: refused before room is made
        // for them (a count of four random bytes would ask for 96 GiB), with
        // the entries it claims or without. One too many first: were the
        // refusal lost, this test would fail at 24 MiB, not ask for 96 GiB.
        refused(
            one_frame(MOST_SEGMENTS as u32 + 1, 0, 0, &[]),
            "one segment too many",
        );
        refused(one_frame(u32::MAX, 0, 0, &[]), "four billion segments");
        refused(
            one_frame(u32::MAX, u32::MAX, u32::MAX, &[]),
            "and as many entries",
        );
        // As many as a store can have are read.
        let file = one_frame(MOST_SEGMENTS as u32, 0, 0, &[]);
        let mut reader = Reader::new(file.as_slice()).unwrap();
        reader.next_frame().unwrap().unwrap();
        assert_eq!(reader.segments.len(), MOST_SEGMENTS);
        // Entries the file ends before are the end, not an error.
        let file = one_frame(2, 2, 0, &entry(0));
        let mut reader = Reader::new(file.as_slice()).unwrap();
        assert!(reader.next_frame().unwrap().is_none());
        assert!(reader.segments.is_empty());
    }

    fn file_len(writer: &Writer<&mut Vec<u8>>) -> usize {
        writer.out.len()
    }

    /// A store with a value of its own in every figure.
    fn every_figure() -> Store {
        Store {
            time_ms: 0x0101,
            store_bytes: 0x0202,
            bytes_written: 0x0303,
            operations: 0x0404,
            reclaimable: 0x0505,
            reader_lag: 0x0606,
            recycled: 0x0707,
            sessions: 0x0808,
            flags: FLAG_CANNOT_GROW | FLAG_USER_READ_NOT_COUNTED,
            read_sessions: 0x0909,
            write_sessions: 0x0a0a,
            background_sessions: 0x0b0b,
            io: Io {
                user_read_bytes: 0x1010,
                user_write_bytes: 0x1111,
                allocated_bytes: 0x1212,
                background_allocated_bytes: 0x1313,
                sync_padding_bytes: 0x1414,
                compactor_bytes_copied: 0x1515,
                promoted_bytes: 0x1616,
                promoted_to_cold_bytes: 0x1717,
                read_samples: 0x1818,
                hot_reads: 0x1919,
                hot_read_bytes: 0x1a1a,
                cold_reads: 0x1b1b,
                cold_read_bytes: 0x1c1c,
                cache_difficulty: 0x1d1d,
            },
        }
    }

    #[test]
    fn a_frame_is_these_bytes() {
        // The file's layout, figure by figure and not through the code that
        // writes it: a change of the order is a change of the version.
        let mut file = Vec::new();
        let header = Header {
            interval_ms: 250,
            segment_bytes: 32 << 20,
            started_ms: 0x7777,
        };
        let mut writer = Writer::new(&mut file, header).unwrap();
        let segments = [segment(0x2121, STATE_READ_ONLY), segment(0, STATE_ACTIVE)];
        let store = every_figure();
        writer.frame(store, &segments, &[0.0, 2.5]).unwrap();
        // A second frame, not a key frame: its flags are the store's.
        writer.frame(store, &segments, &[0.0, 2.5]).unwrap();
        drop(writer);
        let mut said = Vec::new();
        said.extend_from_slice(b"PSISEGT1");
        for value in [3u32, 250] {
            said.extend_from_slice(&value.to_le_bytes());
        }
        for value in [32u64 << 20, 0x7777] {
            said.extend_from_slice(&value.to_le_bytes());
        }
        assert_eq!(file[..32], said[..], "the header");
        let frame = &file[32..];
        let key = FLAG_CANNOT_GROW | FLAG_USER_READ_NOT_COUNTED | FLAG_KEY_FRAME;
        let words: [(usize, u64); 5] = [
            (0, 0x0101),
            (16, 0x0202),
            (24, 0x0303),
            (32, 0x0404),
            (40, 0x0505),
        ];
        for (at, value) in words {
            assert_eq!(u64_at(frame, at), value, "the word at {at}");
        }
        let halves: [(usize, u32); 10] = [
            (8, 2),
            (12, 2),
            (48, 0x0606),
            (52, 0x0707),
            (56, 0x0808),
            (60, key),
            (64, 1),
            (68, 0x0909),
            (72, 0x0a0a),
            (76, 0x0b0b),
        ];
        for (at, value) in halves {
            assert_eq!(u32_at(frame, at), value, "the four bytes at {at}");
        }
        let counters: [u64; 14] = [
            store.io.user_read_bytes,
            store.io.user_write_bytes,
            store.io.allocated_bytes,
            store.io.background_allocated_bytes,
            store.io.sync_padding_bytes,
            store.io.compactor_bytes_copied,
            store.io.promoted_bytes,
            store.io.promoted_to_cold_bytes,
            store.io.read_samples,
            store.io.hot_reads,
            store.io.hot_read_bytes,
            store.io.cold_reads,
            store.io.cold_read_bytes,
            store.io.cache_difficulty,
        ];
        for (place, value) in counters.into_iter().enumerate() {
            assert_eq!(value, 0x1010 + 0x0101 * place as u64, "the test's own");
            assert_eq!(u64_at(frame, 80 + 8 * place), value, "counter {place}");
        }
        // The entries (index, freed, state, age), then the heat entry.
        let entries = &frame[192..];
        assert_eq!(
            [
                u32_at(entries, 0),
                u32_at(entries, 4),
                u32_at(entries, 8),
                u32_at(entries, 20),
                u32_at(entries, 24),
                u32_at(entries, 28)
            ],
            [0, 0x2121, STATE_READ_ONLY, 1, 0, STATE_ACTIVE]
        );
        assert_eq!((u64_at(entries, 12), u64_at(entries, 32)), (7, 7));
        assert_eq!(u32_at(entries, 40), 1);
        assert_eq!(f64::from_bits(u64_at(entries, 44)), 2.5);
        // The second frame: the fixed part alone, with the store's flags.
        let second = &frame[192 + 40 + 12..];
        assert_eq!(second.len(), 192);
        assert_eq!(
            u32_at(second, 60),
            FLAG_CANNOT_GROW | FLAG_USER_READ_NOT_COUNTED
        );
        let mut reader = Reader::new(file.as_slice()).unwrap();
        assert_eq!(
            reader.next_frame().unwrap().unwrap(),
            Store {
                flags: key,
                ..store
            }
        );
        assert_eq!(reader.next_frame().unwrap().unwrap(), store);
    }

    #[test]
    fn a_recording_of_version_2_is_still_read() {
        // As 65b27433f9 wrote it: thirteen counters, none of the bytes
        // promoted into segments that are not pinned.
        let store = every_figure();
        let mut file = Vec::new();
        file.extend_from_slice(MAGIC);
        for value in [2u32, 250] {
            file.extend_from_slice(&value.to_le_bytes());
        }
        for value in [32u64 << 20, 1000] {
            file.extend_from_slice(&value.to_le_bytes());
        }
        for (time_ms, entries) in [(1000u64, 1u32), (1250, 0)] {
            file.extend_from_slice(&time_ms.to_le_bytes());
            for value in [1u32, entries] {
                file.extend_from_slice(&value.to_le_bytes());
            }
            for value in [
                store.store_bytes,
                store.bytes_written,
                store.operations,
                store.reclaimable,
            ] {
                file.extend_from_slice(&value.to_le_bytes());
            }
            for value in [
                store.reader_lag,
                store.recycled,
                store.sessions,
                if entries == 1 { FLAG_KEY_FRAME } else { 0 },
                entries,
                store.read_sessions,
                store.write_sessions,
                store.background_sessions,
            ] {
                file.extend_from_slice(&value.to_le_bytes());
            }
            for value in [
                store.io.user_read_bytes,
                store.io.user_write_bytes,
                store.io.allocated_bytes,
                store.io.background_allocated_bytes,
                store.io.sync_padding_bytes,
                store.io.compactor_bytes_copied,
                store.io.promoted_bytes,
                store.io.read_samples,
                store.io.hot_reads,
                store.io.hot_read_bytes,
                store.io.cold_reads,
                store.io.cold_read_bytes,
                store.io.cache_difficulty,
            ] {
                file.extend_from_slice(&value.to_le_bytes());
            }
            if entries == 1 {
                for value in [0u32, 55, STATE_ACTIVE] {
                    file.extend_from_slice(&value.to_le_bytes());
                }
                file.extend_from_slice(&7u64.to_le_bytes());
                file.extend_from_slice(&0u32.to_le_bytes());
                file.extend_from_slice(&4.5f64.to_le_bytes());
            }
        }
        assert_eq!(file.len(), 32 + 2 * 184 + 20 + 12);
        let mut reader = Reader::new(file.as_slice()).unwrap();
        assert_eq!(reader.version, 2);
        let said = |time_ms, flags| Store {
            time_ms,
            flags,
            io: Io {
                promoted_to_cold_bytes: 0,
                ..store.io
            },
            ..store
        };
        assert_eq!(
            reader.next_frame().unwrap().unwrap(),
            said(1000, FLAG_KEY_FRAME)
        );
        assert_eq!(reader.segments, [segment(55, STATE_ACTIVE)]);
        assert_eq!(reader.reads, [4.5]);
        // The second frame begins where a frame of 184 bytes ends.
        assert_eq!(reader.next_frame().unwrap().unwrap(), said(1250, 0));
        assert_eq!(reader.reads, [4.5]);
        assert!(reader.next_frame().unwrap().is_none());
    }

    #[test]
    fn a_read_that_was_interrupted_goes_on() {
        struct Halting<'a>(&'a [u8], bool);
        impl Read for Halting<'_> {
            fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
                self.1 = !self.1;
                if self.1 {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                // (a byte at a time: every part of a frame is read in pieces)
                let n = bytes.len().min(self.0.len()).min(1);
                bytes[..n].copy_from_slice(&self.0[..n]);
                self.0 = &self.0[n..];
                Ok(n)
            }
        }
        let mut both = entry(1).to_vec();
        both.extend_from_slice(&heat(1));
        let file = one_frame(2, 1, 1, &both);
        let mut reader = Reader::new(Halting(&file, false)).unwrap();
        reader.next_frame().unwrap().unwrap();
        assert_eq!(reader.segments[1].freed, 77);
        assert_eq!(reader.reads, [0.0, 3.5]);
        assert!(reader.next_frame().unwrap().is_none());
    }

    #[test]
    fn the_reads_of_a_segment_are_written_when_they_move() {
        let mut file = Vec::new();
        let header = Header {
            interval_ms: 250,
            segment_bytes: 1,
            started_ms: 0,
        };
        let mut writer = Writer::new(&mut file, header).unwrap();
        let segments = [
            segment(0, STATE_READ_ONLY | STATE_PINNED),
            segment(0, STATE_READ_ONLY),
            segment(0, STATE_ACTIVE),
        ];
        // The key frame: the segments that have reads.
        writer
            .frame(Store::default(), &segments, &[0.0, 2.5, 0.0])
            .unwrap();
        let first = file_len(&writer);
        assert_eq!(first, 32 + FIXED + 3 * ENTRY + HEAT);
        // One moved; a segment the reads do not reach has none.
        writer
            .frame(Store::default(), &segments, &[16.0, 2.5])
            .unwrap();
        assert_eq!(file_len(&writer) - first, FIXED + HEAT);
        writer
            .frame(Store::default(), &segments, &[16.0, 2.5, 1.0e12])
            .unwrap();
        drop(writer);

        let mut reader = Reader::new(file.as_slice()).unwrap();
        reader.next_frame().unwrap().unwrap();
        assert_eq!(reader.reads, [0.0, 2.5, 0.0]);
        reader.next_frame().unwrap().unwrap();
        assert_eq!(reader.reads, [16.0, 2.5, 0.0]);
        assert!(reader.changed.is_empty());
        reader.next_frame().unwrap().unwrap();
        assert_eq!(reader.reads, [16.0, 2.5, 1.0e12]);
        assert!(reader.next_frame().unwrap().is_none());
        // Cut within the last frame's heat entry: that frame is not one,
        // and nothing of it is taken.
        let mut reader = Reader::new(&file[..file.len() - 5]).unwrap();
        reader.next_frame().unwrap().unwrap();
        reader.next_frame().unwrap().unwrap();
        assert!(reader.next_frame().unwrap().is_none());
        assert_eq!(reader.reads, [16.0, 2.5, 0.0]);
    }

    #[test]
    fn segments_that_go_and_come_and_reads_that_start_over() {
        let mut file = Vec::new();
        let header = Header {
            interval_ms: 250,
            segment_bytes: 1,
            started_ms: 0,
        };
        let mut writer = Writer::new(&mut file, header).unwrap();
        let three = [
            segment(1, STATE_READ_ONLY),
            segment(2, STATE_READ_ONLY),
            segment(3, STATE_ACTIVE),
        ];
        writer
            .frame(Store::default(), &three, &[1.0, 2.5, 9.0])
            .unwrap();
        // The file is shorter (another store, or a truncation), then longer
        // again: the segments that come back are new ones.
        writer.frame(Store::default(), &three[..1], &[1.0]).unwrap();
        let again = [
            segment(1, STATE_READ_ONLY),
            segment(0, STATE_FREE),
            segment(5, STATE_ACTIVE),
        ];
        writer
            .frame(Store::default(), &again, &[1.0, 0.0, 4.0])
            .unwrap();
        // A count that went back to nothing, between two key frames.
        writer
            .frame(Store::default(), &again, &[0.0, 0.0, 4.0])
            .unwrap();
        drop(writer);
        let mut reader = Reader::new(file.as_slice()).unwrap();
        reader.next_frame().unwrap().unwrap();
        assert_eq!(reader.reads, [1.0, 2.5, 9.0]);
        reader.next_frame().unwrap().unwrap();
        assert_eq!(reader.segments, three[..1]);
        assert_eq!(reader.reads, [1.0]);
        assert!(reader.changed.is_empty());
        reader.next_frame().unwrap().unwrap();
        assert_eq!(reader.segments, again);
        assert_eq!(reader.changed, [1, 2]);
        assert_eq!(
            reader.reads,
            [1.0, 0.0, 4.0],
            "not what the places had before"
        );
        reader.next_frame().unwrap().unwrap();
        assert_eq!(reader.reads, [0.0, 0.0, 4.0]);
        assert!(reader.next_frame().unwrap().is_none());
    }

    #[test]
    fn a_recording_of_version_1_is_still_read() {
        // As version 1 wrote it: a frame's fixed part ends with `flags`.
        let mut file = Vec::new();
        file.extend_from_slice(MAGIC);
        for value in [1u32, 250] {
            file.extend_from_slice(&value.to_le_bytes());
        }
        for value in [32u64 << 20, 1000] {
            file.extend_from_slice(&value.to_le_bytes());
        }
        let frames = [(1000u64, vec![(0u32, 0u32, STATE_ACTIVE)]), (1250, vec![])];
        for (time_ms, entries) in frames {
            file.extend_from_slice(&time_ms.to_le_bytes());
            file.extend_from_slice(&1u32.to_le_bytes());
            file.extend_from_slice(&(entries.len() as u32).to_le_bytes());
            for value in [1u64 << 25, time_ms * 2, 9, 0] {
                file.extend_from_slice(&value.to_le_bytes());
            }
            for value in [0u32, 0, 5, FLAG_KEY_FRAME] {
                file.extend_from_slice(&value.to_le_bytes());
            }
            for (index, freed, state) in entries {
                for value in [index, freed, state] {
                    file.extend_from_slice(&value.to_le_bytes());
                }
                file.extend_from_slice(&7u64.to_le_bytes());
            }
        }
        let mut reader = Reader::new(file.as_slice()).unwrap();
        assert_eq!(reader.version, 1);
        let frame = reader.next_frame().unwrap().unwrap();
        assert_eq!((frame.time_ms, frame.sessions), (1000, 5));
        assert_eq!((frame.io, frame.read_sessions), (Io::default(), 0));
        assert_eq!(reader.segments, [segment(0, STATE_ACTIVE)]);
        assert_eq!(reader.reads, [0.0]);
        let frame = reader.next_frame().unwrap().unwrap();
        assert_eq!((frame.time_ms, frame.bytes_written), (1250, 2500));
        assert!(reader.next_frame().unwrap().is_none());
    }

    #[test]
    fn a_key_frame_comes_round() {
        let mut file = Vec::new();
        let header = Header {
            interval_ms: 250,
            segment_bytes: 1,
            started_ms: 0,
        };
        let mut writer = Writer::new(&mut file, header).unwrap();
        let segments = [segment(1, STATE_READ_ONLY), segment(2, STATE_READ_ONLY)];
        for frame in 0..=KEY_EVERY {
            let store = Store {
                time_ms: u64::from(frame),
                ..Default::default()
            };
            // (the second segment is read once, in the second frame)
            let reads = [0.0, if frame == 0 { 0.0 } else { 4.0 }];
            writer.frame(store, &segments, &reads).unwrap();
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
        assert_eq!(reader.reads, [0.0, 4.0], "and the reads there are");
    }

    #[test]
    fn a_key_frame_has_the_reads_there_are_and_no_others() {
        // A key frame writes the segments that have reads. A segment whose
        // count is 0 there (it was 5 in every frame before) is not written,
        // and is 0 to the reader all the same.
        let mut file = Vec::new();
        let header = Header {
            interval_ms: 250,
            segment_bytes: 1,
            started_ms: 0,
        };
        let mut writer = Writer::new(&mut file, header).unwrap();
        let segments = [segment(1, STATE_READ_ONLY), segment(2, STATE_READ_ONLY)];
        for frame in 0..=KEY_EVERY {
            let reads = [if frame == KEY_EVERY { 0.0 } else { 5.0 }, 1.0];
            writer.frame(Store::default(), &segments, &reads).unwrap();
        }
        let whole = file_len(&writer);
        drop(writer);
        // (the last frame: its fixed part, both segments, one heat entry)
        let last = whole - (FIXED + 2 * ENTRY + HEAT);
        let mut reader = Reader::new(file.as_slice()).unwrap();
        let mut frames = 0;
        while reader.next_frame().unwrap().is_some() {
            frames += 1;
            if frames == KEY_EVERY {
                assert_eq!(reader.reads, [5.0, 1.0]);
            }
        }
        assert_eq!(frames, KEY_EVERY + 1);
        assert_eq!(reader.reads, [0.0, 1.0]);
        // And a reader that starts at that key frame has the same.
        let mut from_key = file[..32].to_vec();
        from_key.extend_from_slice(&file[last..]);
        let mut reader = Reader::new(from_key.as_slice()).unwrap();
        let store = reader.next_frame().unwrap().unwrap();
        assert_ne!(store.flags & FLAG_KEY_FRAME, 0);
        assert_eq!(reader.reads, [0.0, 1.0]);
        assert_eq!(reader.segments, segments);
    }
}
