//! Which state deltas are merged and when, the delta set at a
//! checkpoint, and the files (`doc/consensus/state-deltas.md`, sections
//! 11 and 12; the design is `doc/src/psibase/state-deltas.md`, "Which
//! ranges are merged", "The delta set", "Order of work on the thread").
//!
//! | Part | |
//! |---|---|
//! | [`Schedule`] | The rule alone: no file, no thread. Given the sizes and ids of the deltas, which stand in the set at each checkpoint, which merges are decided and where each takes its place |
//! | [`set_directory`] | The delta set as one IPFS directory block; its sha256 is the set id |
//! | [`Merger`] | The schedule with the files: runs the merges, a chunk at a time for the long ones, writes each merged delta under its id, the set of each checkpoint, and its own state. One owner, one thread (`state_delta_merger.rs` in a node; `psinoder-delta-merge` over a directory of files) |
//!
//! PROVISIONAL, not approved by the owner: the merge rate R (the third
//! parameter) defaults to 100,000,000 bytes a block. The three
//! parameters are given to the node when it starts; the design has them
//! as numbers in chain state.

use crate::state_delta::{self, CHUNK};
use crate::state_delta_merge::{Merge, Refused};
use psibase::files_format;
use psibase::{Checksum256, StateDeltaRef};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The first block of a chain.
pub const FIRST_BLOCK: u32 = 2;

/// The three parameters of the chain that fix every range and every set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Params {
    /// F: deltas of one level that make one of the next.
    pub fan_out: u32,
    /// L: the lowest merged level. A checkpoint is the last block of a
    /// range of this level.
    pub lowest_level: u32,
    /// R: bytes a block. PROVISIONAL (100,000,000; not approved).
    pub rate: u64,
}

impl Default for Params {
    /// A checkpoint every 512 blocks (8^3): the owner's choice of
    /// 2026-12-14, the same order as a proof-of-work chain's block
    /// interval at one block a second. Above it the levels are 4,096,
    /// 32,768, ... blocks.
    fn default() -> Params {
        Params {
            fan_out: 8,
            lowest_level: 3,
            rate: 100_000_000,
        }
    }
}

impl Params {
    pub fn check(&self) -> Result<(), String> {
        if self.fan_out < 2 || self.lowest_level < 1 || self.rate < 1 {
            return Err("state delta merge: the fan-out is 2 or more, the lowest level and the rate 1 or more".to_string());
        }
        match (self.fan_out as u64).checked_pow(self.lowest_level) {
            Some(span) if (3..=1 << 30).contains(&span) => Ok(()),
            _ => Err(
                "state delta merge: a range of the lowest level has from 3 to 2^30 blocks"
                    .to_string(),
            ),
        }
    }

    /// The blocks of a range of level `level`. `None`: more than any chain has.
    pub fn span(&self, level: u32) -> Option<u64> {
        (self.fan_out as u64)
            .checked_pow(level)
            .filter(|span| *span <= 1 << 32)
    }

    fn lowest_span(&self) -> u64 {
        self.span(self.lowest_level).expect("checked")
    }

    /// The first checkpoint at or after block `block`.
    pub fn checkpoint_at_or_after(&self, block: u64) -> u64 {
        let span = self.lowest_span();
        (block + 1).max(FIRST_BLOCK as u64 + 1).div_ceil(span) * span - 1
    }

    /// The blocks of the level-L range that ends at `checkpoint`: from
    /// the chain's first block if the range holds it.
    pub fn range_at(&self, checkpoint: u32) -> (u32, u32) {
        (
            (checkpoint as u64 + 1 - self.lowest_span()).max(FIRST_BLOCK as u64) as u32,
            checkpoint,
        )
    }
}

/// What a delta is in the set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Base,
    Level(u32),
}

/// What is known of a finished delta: what names it, and the bytes of
/// every block of its IPFS file (the `Tsize` of a link to it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Made {
    pub reference: StateDeltaRef,
    pub tsize: u64,
}

/// A delta that stands in the set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub first: u32,
    pub last: u32,
    pub kind: Kind,
    pub made: Made,
    /// An input of a merge that is decided: in no other merge.
    pub reserved: bool,
}

impl Entry {
    /// `%08x-%08x`: the entry's name in the set.
    pub fn name(&self) -> String {
        format!("{:08x}-{:08x}", self.first, self.last)
    }
}

/// A merge that is decided: its inputs are the entries of its range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decided {
    pub first: u32,
    pub last: u32,
    pub kind: Kind,
    /// The checkpoint at which the result takes its place.
    pub place: u32,
    /// The bytes of the inputs.
    pub bytes: u64,
}

/// The rule: which deltas stand, which merges are decided. The same on
/// every node for the same chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    pub params: Params,
    /// In the order of their ranges, each beginning after the one before.
    pub entries: Vec<Entry>,
    pub decided: Vec<Decided>,
    /// The last checkpoint done.
    pub checkpoint: Option<u32>,
}

impl Schedule {
    pub fn new(params: Params) -> Schedule {
        Schedule {
            params,
            entries: Vec::new(),
            decided: Vec::new(),
            checkpoint: None,
        }
    }

    pub fn next_checkpoint(&self) -> u64 {
        match self.checkpoint {
            Some(done) => done as u64 + self.params.lowest_span(),
            None => self.params.checkpoint_at_or_after(FIRST_BLOCK as u64),
        }
    }

    /// Step 0: the decided merges that take their place at `checkpoint`,
    /// in the order of their places, then of their ranges.
    pub fn due(&self, checkpoint: u32) -> Vec<Decided> {
        let mut due: Vec<Decided> = self
            .decided
            .iter()
            .filter(|d| d.place <= checkpoint)
            .copied()
            .collect();
        due.sort_by_key(|d| (d.place, d.first));
        due
    }

    /// The entries that are the inputs of `decided`.
    pub fn inputs_of(&self, decided: &Decided) -> Vec<&Entry> {
        self.entries
            .iter()
            .filter(|e| e.first >= decided.first && e.last <= decided.last)
            .collect()
    }

    /// Step 0 for one merge: its inputs leave the set and its result stands.
    pub fn place(&mut self, decided: &Decided, made: Made) {
        let from = self
            .entries
            .iter()
            .position(|e| e.first == decided.first)
            .expect("the inputs stand");
        let to = self
            .entries
            .iter()
            .position(|e| e.last == decided.last)
            .expect("the inputs stand");
        let entry = Entry {
            first: decided.first,
            last: decided.last,
            kind: decided.kind,
            made,
            reserved: false,
        };
        self.entries.splice(from..=to, [entry]);
        self.decided.retain(|d| d != decided);
    }

    /// Step 1: the level-L delta of the range that ends at the checkpoint stands.
    pub fn stand(&mut self, first: u32, last: u32, made: Made) {
        assert!(
            self.entries.last().is_none_or(|e| e.last + 1 == first),
            "the ranges adjoin"
        );
        self.entries.push(Entry {
            first,
            last,
            kind: Kind::Level(self.params.lowest_level),
            made,
            reserved: false,
        });
    }

    fn decide(&mut self, checkpoint: u32, from: usize, to: usize, kind: Kind) -> Decided {
        let bytes: u64 = self.entries[from..to]
            .iter()
            .map(|e| e.made.reference.size)
            .sum();
        // PROVISIONAL: R. The result is never in the deciding checkpoint's set.
        let delay = bytes.div_ceil(self.params.rate).max(1);
        let place = self
            .params
            .checkpoint_at_or_after(checkpoint as u64 + delay);
        for entry in &mut self.entries[from..to] {
            entry.reserved = true;
        }
        let decided = Decided {
            first: self.entries[from].first,
            last: self.entries[to - 1].last,
            kind,
            place: u32::try_from(place).unwrap_or(u32::MAX),
            bytes,
        };
        self.decided.push(decided);
        decided
    }

    /// Steps 2 and 3 at `checkpoint`, after steps 0 and 1: each level
    /// upward, then the base. Returns what was decided.
    pub fn decide_at(&mut self, checkpoint: u32) -> Vec<Decided> {
        let mut out = Vec::new();
        let fan_out = self.params.fan_out as usize;
        // Step 2. A level-k range: F deltas of level k - 1 that stand side
        // by side, none reserved, the first at the range's first block.
        let mut level = self.params.lowest_level + 1;
        while let Some(span) = self.params.span(level) {
            let mut i = 0;
            while i + fan_out <= self.entries.len() {
                let first = &self.entries[i];
                // (the chain's first range begins at its first block)
                let nominal = if first.first == FIRST_BLOCK {
                    0
                } else {
                    first.first as u64
                };
                let whole = nominal % span == 0
                    && self.entries[i..i + fan_out]
                        .iter()
                        .all(|e| e.kind == Kind::Level(level - 1) && !e.reserved);
                if whole {
                    out.push(self.decide(checkpoint, i, i + fan_out, Kind::Level(level)));
                    i += fan_out;
                } else {
                    i += 1;
                }
            }
            level += 1;
        }
        // Step 3. The base: the merged deltas that adjoin it, up to the
        // first that is reserved.
        if !self.decided.iter().any(|d| d.kind == Kind::Base) {
            let has_base = self.entries.first().is_some_and(|e| e.kind == Kind::Base);
            let from = has_base as usize;
            let run = self.entries[from..]
                .iter()
                .take_while(|e| !e.reserved)
                .count();
            let sum: u64 = self.entries[from..from + run]
                .iter()
                .map(|e| e.made.reference.size)
                .sum();
            let base = if has_base {
                self.entries[0].made.reference.size
            } else {
                0
            };
            if run > 0 && 2 * sum >= base {
                out.push(self.decide(checkpoint, 0, from + run, Kind::Base));
            }
        }
        out
    }

    /// Step 4: the checkpoint is done.
    pub fn done(&mut self, checkpoint: u32) {
        self.checkpoint = Some(checkpoint);
    }

    /// The state as text: what a node keeps through a restart, and what a
    /// joining node is given with the set.
    pub fn to_text(&self) -> String {
        let kind = |kind: Kind| match kind {
            Kind::Base => "base".to_string(),
            Kind::Level(level) => level.to_string(),
        };
        let mut out = format!(
            "state-delta-merge 1\nparams {} {} {}\ncheckpoint {}\n",
            self.params.fan_out,
            self.params.lowest_level,
            self.params.rate,
            self.checkpoint
                .map_or("none".to_string(), |c| c.to_string())
        );
        for e in &self.entries {
            out += &format!(
                "entry {} {} {} {} {} {} {}\n",
                e.first,
                e.last,
                kind(e.kind),
                files_format::hex(&e.made.reference.id[..]),
                e.made.reference.size,
                e.made.tsize,
                e.reserved as u8
            );
        }
        for d in &self.decided {
            out += &format!(
                "decided {} {} {} {} {}\n",
                d.first,
                d.last,
                kind(d.kind),
                d.place,
                d.bytes
            );
        }
        out
    }

    /// [`Self::to_text`] read back; lines of other kinds are given to `other`.
    pub fn from_text(
        text: &str,
        mut other: impl FnMut(&[&str]) -> Option<()>,
    ) -> Result<Schedule, String> {
        let bad = || "not the state of a state delta merge".to_string();
        fn number<T: std::str::FromStr>(text: &str) -> Result<T, String> {
            text.parse()
                .map_err(|_| "not the state of a state delta merge".to_string())
        }
        let kind = |text: &str| -> Result<Kind, String> {
            Ok(if text == "base" {
                Kind::Base
            } else {
                Kind::Level(number(text)?)
            })
        };
        let mut lines = text.lines();
        if lines.next() != Some("state-delta-merge 1") {
            return Err(bad());
        }
        let mut schedule = Schedule::new(Params::default());
        for line in lines {
            let words: Vec<&str> = line.split(' ').collect();
            match (words[0], words.len()) {
                ("params", 4) => {
                    schedule.params = Params {
                        fan_out: number(words[1])?,
                        lowest_level: number(words[2])?,
                        rate: number(words[3])?,
                    };
                    schedule.params.check()?;
                }
                ("checkpoint", 2) => {
                    schedule.checkpoint = if words[1] == "none" {
                        None
                    } else {
                        Some(number(words[1])?)
                    }
                }
                ("entry", 8) => schedule.entries.push(Entry {
                    first: number(words[1])?,
                    last: number(words[2])?,
                    kind: kind(words[3])?,
                    made: Made {
                        reference: StateDeltaRef {
                            id: id_of_hex(words[4]).ok_or_else(bad)?,
                            size: number(words[5])?,
                        },
                        tsize: number(words[6])?,
                    },
                    reserved: words[7] == "1",
                }),
                ("decided", 6) => schedule.decided.push(Decided {
                    first: number(words[1])?,
                    last: number(words[2])?,
                    kind: kind(words[3])?,
                    place: number(words[4])?,
                    bytes: number(words[5])?,
                }),
                _ => other(&words).ok_or_else(bad)?,
            }
        }
        Ok(schedule)
    }
}

/// The content id of a delta's file: of its one chunk, or of its root node.
pub fn cid_of(reference: &StateDeltaRef) -> files_format::Cid {
    if reference.size as usize <= CHUNK {
        files_format::Cid::raw(reference.id.into())
    } else {
        files_format::Cid::node(reference.id.into())
    }
}

/// The delta set: one IPFS directory block (dag-pb, UnixFS directory, as
/// the `ipfs` service writes a folder), one link a delta in the order of
/// the ranges, named `%08x-%08x`, with the delta's content id and the
/// bytes of every block of its file.
pub fn set_directory(entries: &[Entry]) -> Vec<u8> {
    let entries: Vec<files_format::Entry> = entries
        .iter()
        .map(|e| files_format::Entry {
            name: e.name(),
            cid: cid_of(&e.made.reference),
            tsize: e.made.tsize,
            kind: files_format::FILE,
            encoding: files_format::PLAIN,
        })
        .collect();
    files_format::folder_node(&entries)
}

/// The set id: the sha256 of the directory block.
pub fn set_id(directory: &[u8]) -> Checksum256 {
    files_format::sha256(directory).into()
}

/// The set of a checkpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetAt {
    pub checkpoint: u32,
    pub id: Checksum256,
    pub directory: Vec<u8>,
    pub entries: Vec<Entry>,
}

impl SetAt {
    /// `checkpoint <block> set <set id> : <name> <delta id> <size> ...`:
    /// the line the two nodes' tools print, to be compared.
    pub fn line(&self) -> String {
        let mut line = format!(
            "checkpoint {} set {} :",
            self.checkpoint,
            files_format::hex(&self.id[..])
        );
        for e in &self.entries {
            line += &format!(
                " {} {} {}",
                e.name(),
                files_format::hex(&e.made.reference.id[..]),
                e.made.reference.size
            );
        }
        line
    }
}

// ---- the files -------------------------------------------------------------

/// What names the delta of `chunks` (the sha256 and length of each 1 MiB
/// of its bytes), and the bytes of every block of its file.
pub fn made_of(chunks: &[(files_format::Digest, u32)]) -> Made {
    let (cid, tsize) = files_format::file_link(chunks);
    Made {
        reference: StateDeltaRef {
            id: cid.digest.into(),
            size: chunks.iter().map(|c| c.1 as u64).sum(),
        },
        tsize,
    }
}

/// [`made_of`] of bytes in memory.
pub fn made_of_bytes(bytes: &[u8]) -> Made {
    made_of(&state_delta::chunks_of(bytes))
}

/// A file mapped for reading. A delta's file is complete before it is
/// read and never changed.
pub struct Mapped {
    at: *const u8,
    len: usize,
}

// (read-only memory that nothing writes)
unsafe impl Send for Mapped {}

impl Mapped {
    pub fn open(path: &Path) -> std::io::Result<Mapped> {
        use std::os::fd::AsRawFd;
        let file = std::fs::File::open(path)?;
        let len = file.metadata()?.len() as usize;
        if len == 0 {
            return Ok(Mapped {
                at: std::ptr::NonNull::dangling().as_ptr(),
                len: 0,
            });
        }
        // SAFETY: a private read-only mapping of a file this process has open.
        let at = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ,
                libc::MAP_PRIVATE,
                file.as_raw_fd(),
                0,
            )
        };
        if at == libc::MAP_FAILED {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Mapped {
            at: at as *const u8,
            len,
        })
    }
}

impl AsRef<[u8]> for Mapped {
    fn as_ref(&self) -> &[u8] {
        // SAFETY: mapped for `len` bytes until dropped.
        unsafe { std::slice::from_raw_parts(self.at, self.len) }
    }
}

impl Drop for Mapped {
    fn drop(&mut self) {
        if self.len != 0 {
            // SAFETY: the mapping made in `open`.
            unsafe { libc::munmap(self.at as *mut libc::c_void, self.len) };
        }
    }
}

/// An input of a merge: bytes in memory or a mapped file.
pub enum Bytes {
    Owned(Vec<u8>),
    Mapped(Mapped),
}

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        match self {
            Bytes::Owned(bytes) => bytes,
            Bytes::Mapped(mapped) => mapped.as_ref(),
        }
    }
}

/// Where the merge thread's time went, and the bytes.
#[derive(Debug, Clone, Copy, Default)]
pub struct Times {
    /// Comparing and joining records (the inputs are paged in here).
    pub merge: Duration,
    /// The sha256 of each chunk of the output.
    pub hash: Duration,
    /// Writing the output.
    pub write: Duration,
    pub input_bytes: u64,
    pub output_bytes: u64,
    pub merges: u64,
}

/// The file of a merged delta as it is written: cut every 1 MiB, each
/// chunk hashed, then written. Named by its id when it is whole.
struct Output {
    directory: PathBuf,
    partial: PathBuf,
    file: std::fs::File,
    buffer: Vec<u8>,
    chunks: Vec<(files_format::Digest, u32)>,
}

impl Output {
    fn new(directory: &Path, first: u32, last: u32) -> std::io::Result<Output> {
        std::fs::create_dir_all(directory)?;
        let partial = directory.join(format!("{first:08x}-{last:08x}.partial"));
        let file = std::fs::File::create(&partial)?;
        Ok(Output {
            directory: directory.to_path_buf(),
            partial,
            file,
            buffer: Vec::with_capacity(2 * CHUNK),
            chunks: Vec::new(),
        })
    }

    /// Hashes and writes the whole chunks of the buffer (all of it at the end).
    fn flush(&mut self, end: bool, times: &mut Times) -> std::io::Result<()> {
        let mut at = 0;
        while self.buffer.len() - at >= CHUNK || (end && at < self.buffer.len()) {
            let chunk = &self.buffer[at..(at + CHUNK).min(self.buffer.len())];
            let started = Instant::now();
            self.chunks
                .push((psibase::sha256(chunk).into(), chunk.len() as u32));
            let hashed = Instant::now();
            self.file.write_all(chunk)?;
            times.hash += hashed - started;
            times.write += hashed.elapsed();
            times.output_bytes += chunk.len() as u64;
            at += chunk.len();
        }
        self.buffer.drain(..at);
        Ok(())
    }

    fn finish(mut self, times: &mut Times) -> std::io::Result<Made> {
        self.flush(true, times)?;
        let made = made_of(&self.chunks);
        let started = Instant::now();
        drop(self.file);
        std::fs::rename(&self.partial, file_of(&self.directory, &made.reference.id))?;
        times.write += started.elapsed();
        Ok(made)
    }
}

/// The id a word of the merge state, or of a kept schedule, names: the
/// word is exactly the hex the node writes for the id
/// (`files_format::hex`), in its letter case. The same id in the other
/// case, or with anything about it, names nothing: the text is one this
/// node did not write.
pub fn id_of_hex(word: &str) -> Option<Checksum256> {
    files_format::digest_of_hex(word)
        .filter(|id| files_format::hex(id) == word)
        .map(Into::into)
}

/// The file of the merged delta `id` in `directory`.
pub fn file_of(directory: &Path, id: &Checksum256) -> PathBuf {
    directory.join(format!("{}.delta", files_format::hex(&id[..])))
}

/// One merge into a file, a step at a time.
struct Job {
    merge: Merge<Bytes>,
    output: Output,
}

impl Job {
    fn step(&mut self, at_least: usize, times: &mut Times) -> Result<bool, String> {
        let started = Instant::now();
        let done = self
            .merge
            .step(&mut self.output.buffer, at_least)
            .map_err(|e: Refused| e.to_string())?;
        times.merge += started.elapsed();
        self.output.flush(false, times).map_err(|e| e.to_string())?;
        Ok(done)
    }
}

/// The file of the schedule at `checkpoint` among the sets
/// ([`Schedule::to_text`]), `<%08x>.state`.
pub fn schedule_file(sets: &Path, checkpoint: u32) -> PathBuf {
    sets.join(format!("{checkpoint:08x}.state"))
}

/// Keeps `schedule` beside the set of its checkpoint: written under
/// another name and renamed when whole.
pub fn keep_schedule(sets: &Path, schedule: &Schedule) -> Result<(), String> {
    let Some(checkpoint) = schedule.checkpoint else {
        return Ok(());
    };
    let path = schedule_file(sets, checkpoint);
    let partial = path.with_extension("state-partial");
    std::fs::write(&partial, schedule.to_text())
        .and_then(|()| std::fs::rename(&partial, &path))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// The checkpoint a file of the sets directory is named for: `name` is
/// exactly what [`schedule_file`] writes, eight lower-case hex digits and
/// `suffix`. Any other name is not a file of ours and names no checkpoint:
/// a number is not read out of it (a reader of numbers takes `+0000007`,
/// and the file `00000007` is another file).
pub fn checkpoint_of_name(name: &str, suffix: &str) -> Option<u32> {
    let digits = name.strip_suffix(suffix)?;
    let number = u32::from_str_radix(digits, 16).ok()?;
    (format!("{number:08x}") == digits).then_some(number)
}

/// The block a file among the block deltas is named for: `name` is exactly
/// a block id in upper-case hex and `.delta`, as the node writes it, and a
/// block's id begins with its number. Any other name names no block.
pub fn block_of_delta_name(name: &str) -> Option<u32> {
    let id = name.strip_suffix(".delta")?;
    if id.len() != 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
    {
        return None;
    }
    u32::from_str_radix(&id[..8], 16).ok()
}

/// The newest checkpoint below `before` whose schedule is kept in `sets`
/// ([`keep_schedule`]), with that schedule. `None`: there is none.
pub fn schedule_before(sets: &Path, before: u32) -> Option<Schedule> {
    let mut found: Option<u32> = None;
    for file in std::fs::read_dir(sets).ok()?.flatten() {
        let name = file.file_name();
        let Some(checkpoint) = name
            .to_str()
            .and_then(|name| checkpoint_of_name(name, ".state"))
        else {
            continue;
        };
        if checkpoint < before && found.is_none_or(|best| checkpoint > best) {
            found = Some(checkpoint);
        }
    }
    let checkpoint = found?;
    let text = std::fs::read_to_string(schedule_file(sets, checkpoint)).ok()?;
    Schedule::from_text(&text, |_| None)
        .ok()
        .filter(|schedule| schedule.checkpoint == Some(checkpoint))
}

/// The schedule with the files. One owner.
pub struct Merger {
    pub schedule: Schedule,
    /// Where merged deltas are, each `<delta id>.delta`.
    merged: PathBuf,
    /// Where the directory block of each checkpoint's set is kept, `<%08x>.set`.
    sets: Option<PathBuf>,
    /// The file of this state.
    state: Option<PathBuf>,
    /// Decided merges that are done before their place.
    ready: HashMap<(u32, u32), Made>,
    jobs: HashMap<(u32, u32), Job>,
    pub times: Times,
    /// For the tests of a stop in the middle of a merge: every merge
    /// waits this long with its file written and not yet named.
    pub pause: Option<Duration>,
}

impl Merger {
    /// `merged`: the directory of the merged deltas. `sets`, `state`:
    /// where the sets and the state are kept, if they are. A state that
    /// is there is taken up: it must be of the same parameters.
    pub fn open(
        params: Params,
        merged: &Path,
        sets: Option<&Path>,
        state: Option<&Path>,
    ) -> Result<Merger, String> {
        params.check()?;
        std::fs::create_dir_all(merged).map_err(|e| format!("{}: {e}", merged.display()))?;
        let mut merger = Merger {
            schedule: Schedule::new(params),
            merged: merged.to_path_buf(),
            sets: sets.map(Path::to_path_buf),
            state: state.map(Path::to_path_buf),
            ready: HashMap::new(),
            jobs: HashMap::new(),
            times: Times::default(),
            pause: None,
        };
        // What a merge that was under way left.
        if let Ok(files) = std::fs::read_dir(merged) {
            for file in files.flatten() {
                if file.path().extension().is_some_and(|e| e == "partial") {
                    let _ = std::fs::remove_file(file.path());
                }
            }
        }
        if let Some(text) = state.and_then(|path| std::fs::read_to_string(path).ok()) {
            merger.adopt(&text)?;
            if merger.schedule.params != params {
                return Err(format!(
                    "state delta merge: this node's merged deltas were made with fan-out {}, lowest level {} and rate {}, and it is started with {}, {} and {}",
                    merger.schedule.params.fan_out,
                    merger.schedule.params.lowest_level,
                    merger.schedule.params.rate,
                    params.fan_out,
                    params.lowest_level,
                    params.rate
                ));
            }
        }
        Ok(merger)
    }

    /// Takes up a state ([`Self::state_text`]).
    pub fn adopt(&mut self, text: &str) -> Result<(), String> {
        let mut ready = HashMap::new();
        self.schedule = Schedule::from_text(text, |words| {
            if words[0] != "ready" || words.len() != 6 {
                return None;
            }
            let made = Made {
                reference: StateDeltaRef {
                    id: id_of_hex(words[3])?,
                    size: words[4].parse().ok()?,
                },
                tsize: words[5].parse().ok()?,
            };
            ready.insert((words[1].parse().ok()?, words[2].parse().ok()?), made);
            Some(())
        })?;
        // (a result whose file is not there is made again)
        ready.retain(|_, made| file_of(&self.merged, &made.reference.id).exists());
        self.ready = ready;
        self.jobs.clear();
        Ok(())
    }

    /// The schedule, and the decided merges that are done.
    pub fn state_text(&self) -> String {
        let mut text = self.schedule.to_text();
        let mut ready: Vec<_> = self.ready.iter().collect();
        ready.sort_by_key(|(range, _)| **range);
        for ((first, last), made) in ready {
            text += &format!(
                "ready {first} {last} {} {} {}\n",
                files_format::hex(&made.reference.id[..]),
                made.reference.size,
                made.tsize
            );
        }
        text
    }

    fn keep_state(&self) -> Result<(), String> {
        let Some(path) = &self.state else {
            return Ok(());
        };
        let partial = path.with_extension("partial");
        std::fs::write(&partial, self.state_text())
            .and_then(|()| std::fs::rename(&partial, path))
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn merged_directory(&self) -> &Path {
        &self.merged
    }

    /// Every delta this state names: those that stand, and the merges
    /// that are done before their place.
    pub fn names(&self) -> std::collections::BTreeSet<Checksum256> {
        let standing = self
            .schedule
            .entries
            .iter()
            .map(|entry| entry.made.reference.id);
        standing
            .chain(self.ready.values().map(|made| made.reference.id))
            .collect()
    }

    /// The files the merges under way are writing.
    pub fn writing(&self) -> std::collections::BTreeSet<PathBuf> {
        self.jobs
            .values()
            .map(|job| job.output.partial.clone())
            .collect()
    }

    fn job_of(&mut self, decided: &Decided) -> Result<&mut Job, String> {
        let range = (decided.first, decided.last);
        if !self.jobs.contains_key(&range) {
            let mut inputs = Vec::new();
            for entry in self.schedule.inputs_of(decided) {
                let path = file_of(&self.merged, &entry.made.reference.id);
                let mapped = Mapped::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                if mapped.as_ref().len() as u64 != entry.made.reference.size {
                    return Err(format!(
                        "{}: not the {} bytes of the delta",
                        path.display(),
                        entry.made.reference.size
                    ));
                }
                self.times.input_bytes += entry.made.reference.size;
                inputs.push(Bytes::Mapped(mapped));
            }
            let merge =
                Merge::new(inputs, decided.kind == Kind::Base).map_err(|e| e.to_string())?;
            let output = Output::new(&self.merged, decided.first, decided.last)
                .map_err(|e| e.to_string())?;
            self.times.merges += 1;
            self.jobs.insert(range, Job { merge, output });
        }
        Ok(self.jobs.get_mut(&range).expect("there"))
    }

    /// A step of `decided`: at least `at_least` bytes of its output, or
    /// to its end. `true`: it is done.
    fn step(&mut self, decided: &Decided, at_least: usize) -> Result<bool, String> {
        let range = (decided.first, decided.last);
        if self.ready.contains_key(&range) {
            return Ok(true);
        }
        let mut times = self.times;
        let job = self.job_of(decided)?;
        let done = job.step(at_least, &mut times);
        self.times = Times {
            input_bytes: self.times.input_bytes,
            merges: self.times.merges,
            ..times
        };
        match done {
            Ok(false) => Ok(false),
            Ok(true) => {
                let job = self.jobs.remove(&range).expect("there");
                if let Some(pause) = self.pause {
                    std::thread::sleep(pause);
                }
                let mut times = self.times;
                let made = job.output.finish(&mut times).map_err(|e| e.to_string())?;
                self.times = times;
                self.ready.insert(range, made);
                self.keep_state()?;
                Ok(true)
            }
            Err(e) => {
                // A refused merge writes nothing.
                if let Some(job) = self.jobs.remove(&range) {
                    let _ = std::fs::remove_file(&job.output.partial);
                }
                Err(format!("blocks {} to {}: {e}", decided.first, decided.last))
            }
        }
    }

    /// Between checkpoints: a step of the decided merge whose place comes
    /// first and that is not done. `false`: there is none.
    pub fn work(&mut self, at_least: usize) -> Result<bool, String> {
        let next = self
            .schedule
            .decided
            .iter()
            .filter(|d| !self.ready.contains_key(&(d.first, d.last)))
            .min_by_key(|d| (d.place, d.first))
            .copied();
        match next {
            Some(decided) => self.step(&decided, at_least).map(|_| true),
            None => Ok(false),
        }
    }

    /// The checkpoint `checkpoint`, which is the next: steps 0 to 4 of
    /// the rule. `block_delta(n)`: the canonical bytes of the delta of
    /// block n. An error leaves the merger as it was before the call, but
    /// for merges that were finished.
    pub fn checkpoint(
        &mut self,
        checkpoint: u32,
        block_delta: &mut dyn FnMut(u32) -> Result<Vec<u8>, String>,
    ) -> Result<SetAt, String> {
        assert_eq!(
            checkpoint as u64,
            self.schedule.next_checkpoint(),
            "checkpoints are done in order"
        );
        // The level-L merge first, into its file: nothing of the schedule
        // is changed until every result of this checkpoint is at hand.
        let (first, last) = self.schedule.params.range_at(checkpoint);
        let mut inputs = Vec::new();
        for block in first..=last {
            let bytes = block_delta(block)?;
            self.times.input_bytes += bytes.len() as u64;
            inputs.push(Bytes::Owned(bytes));
        }
        let level = if inputs.len() == 1 {
            // A range of one block: its delta is the block's.
            let bytes = inputs.pop().expect("one");
            let made = made_of_bytes(bytes.as_ref());
            let path = file_of(&self.merged, &made.reference.id);
            std::fs::write(&path, bytes.as_ref())
                .map_err(|e| format!("{}: {e}", path.display()))?;
            made
        } else {
            self.times.merges += 1;
            let mut job = Job {
                merge: Merge::new(inputs, false)
                    .map_err(|e| format!("blocks {first} to {last}: {e}"))?,
                output: Output::new(&self.merged, first, last).map_err(|e| e.to_string())?,
            };
            let mut times = self.times;
            let result = loop {
                match job.step(8 * CHUNK, &mut times) {
                    Ok(true) => {
                        if let Some(pause) = self.pause {
                            std::thread::sleep(pause);
                        }
                        break job.output.finish(&mut times).map_err(|e| e.to_string());
                    }
                    Ok(false) => {}
                    Err(e) => {
                        let _ = std::fs::remove_file(&job.output.partial);
                        break Err(format!("blocks {first} to {last}: {e}"));
                    }
                }
            };
            self.times = times;
            result?
        };
        // Step 0: what takes its place here is finished first.
        let due = self.schedule.due(checkpoint);
        for decided in &due {
            while !self.step(decided, 8 * CHUNK)? {}
        }
        for decided in &due {
            let made = self
                .ready
                .remove(&(decided.first, decided.last))
                .expect("finished");
            self.schedule.place(decided, made);
        }
        // Step 1.
        self.schedule.stand(first, last, level);
        // Steps 2 and 3.
        self.schedule.decide_at(checkpoint);
        // Step 4.
        self.schedule.done(checkpoint);
        let directory = set_directory(&self.schedule.entries);
        let set = SetAt {
            checkpoint,
            id: set_id(&directory),
            directory,
            entries: self.schedule.entries.clone(),
        };
        if let Some(sets) = &self.sets {
            std::fs::create_dir_all(sets).map_err(|e| format!("{}: {e}", sets.display()))?;
            let path = sets.join(format!("{checkpoint:08x}.set"));
            std::fs::write(&path, &set.directory)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            // The schedule at this checkpoint, beside its set: what a node
            // that joins from this set (and not from the newest) is given
            // to go on merging from.
            keep_schedule(sets, &self.schedule)?;
        }
        self.keep_state()?;
        Ok(set)
    }

    /// The set of the last checkpoint done.
    pub fn set(&self) -> Option<SetAt> {
        let checkpoint = self.schedule.checkpoint?;
        let directory = set_directory(&self.schedule.entries);
        Some(SetAt {
            checkpoint,
            id: set_id(&directory),
            directory,
            entries: self.schedule.entries.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(size: u64) -> Made {
        Made {
            reference: StateDeltaRef {
                id: [size as u8; 32].into(),
                size,
            },
            tsize: size,
        }
    }

    /// The rule alone, with made-up sizes: every level-L delta is 100
    /// bytes and a merged one is the sum of its inputs.
    fn run(params: Params, checkpoints: u32, mut see: impl FnMut(u32, &Schedule, &[Decided])) {
        let mut schedule = Schedule::new(params);
        for _ in 0..checkpoints {
            let checkpoint = schedule.next_checkpoint() as u32;
            for decided in schedule.due(checkpoint) {
                assert!(
                    decided.place == checkpoint,
                    "a result takes its place at its checkpoint"
                );
                let size = schedule
                    .inputs_of(&decided)
                    .iter()
                    .map(|e| e.made.reference.size)
                    .sum();
                assert_eq!(size, decided.bytes);
                assert!(schedule.inputs_of(&decided).iter().all(|e| e.reserved));
                schedule.place(&decided, made(size));
            }
            let (first, last) = params.range_at(checkpoint);
            schedule.stand(first, last, made(100));
            let decided = schedule.decide_at(checkpoint);
            schedule.done(checkpoint);
            // the ranges adjoin, from the first block to the checkpoint
            assert_eq!(schedule.entries[0].first, FIRST_BLOCK);
            assert_eq!(schedule.entries.last().unwrap().last, checkpoint);
            for pair in schedule.entries.windows(2) {
                assert_eq!(pair[0].last + 1, pair[1].first);
            }
            // every reserved entry is the input of one decided merge
            for entry in &schedule.entries {
                let within = schedule
                    .decided
                    .iter()
                    .filter(|d| d.first <= entry.first && entry.last <= d.last)
                    .count();
                assert_eq!(within, entry.reserved as usize);
            }
            assert_eq!(
                Schedule::from_text(&schedule.to_text(), |_| None).unwrap(),
                schedule
            );
            see(checkpoint, &schedule, &decided);
        }
    }

    fn shape(schedule: &Schedule) -> String {
        schedule
            .entries
            .iter()
            .map(|e| {
                let kind = match e.kind {
                    Kind::Base => "b".to_string(),
                    Kind::Level(level) => level.to_string(),
                };
                format!(
                    "{}-{}:{kind}{}",
                    e.first,
                    e.last,
                    if e.reserved { "*" } else { "" }
                )
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn the_schedule_with_a_fan_out_of_four() {
        let params = Params {
            fan_out: 4,
            lowest_level: 1,
            rate: 100_000_000,
        };
        let mut seen = Vec::new();
        run(params, 13, |checkpoint, schedule, _| {
            seen.push(format!("{checkpoint}: {}", shape(schedule)))
        });
        assert_eq!(
            seen,
            [
                // no base: the rule for it holds at once, over the one delta
                "3: 2-3:1*",
                "7: 2-3:b* 4-7:1*",
                "11: 2-7:b* 8-11:1*",
                "15: 2-11:b 12-15:1",
                "19: 2-11:b* 12-15:1* 16-19:1*",
                "23: 2-19:b 20-23:1",
                "27: 2-19:b 20-23:1 24-27:1",
                "31: 2-19:b* 20-23:1* 24-27:1* 28-31:1*",
                "35: 2-31:b 32-35:1",
                "39: 2-31:b 32-35:1 36-39:1",
                "43: 2-31:b 32-35:1 36-39:1 40-43:1",
                // four of level 1 stand: level 2 is decided; the base's run is empty
                "47: 2-31:b 32-35:1* 36-39:1* 40-43:1* 44-47:1*",
                "51: 2-31:b* 32-47:2* 48-51:1*",
            ]
        );
    }

    #[test]
    fn a_result_takes_its_place_at_the_first_checkpoint_the_rate_allows() {
        // 100 bytes a level-1 delta, 30 bytes a block: a merge of 400
        // bytes is 14 blocks, so the first checkpoint at 47 + 14 or after: 63.
        let params = Params {
            fan_out: 4,
            lowest_level: 1,
            rate: 30,
        };
        let mut places = Vec::new();
        run(params, 40, |checkpoint, _, decided| {
            for d in decided {
                assert!(d.place > checkpoint);
                let least = checkpoint as u64 + d.bytes.div_ceil(30);
                assert!(
                    d.place as u64 >= least && (d.place as u64) < least + 4,
                    "{d:?}"
                );
                assert_eq!((d.place + 1) % 4, 0);
                places.push((checkpoint, d.first, d.last, d.kind, d.place));
            }
        });
        // the first base: 100 bytes, 4 blocks: decided at 3, in place at 7
        assert_eq!(places[0], (3, 2, 3, Kind::Base, 7));
        assert!(places.iter().any(|p| matches!(p.3, Kind::Level(2))));
        // a level and a move of the base decided at one checkpoint
        assert!(
            places.contains(&(47, 32, 47, Kind::Level(2), 63))
                && places.contains(&(47, 2, 31, Kind::Base, 75)),
            "{places:?}"
        );
    }

    #[test]
    fn checkpoints_and_ranges() {
        // The default: a checkpoint every 512 blocks.
        let params = Params::default();
        assert_eq!((params.fan_out, params.lowest_level), (8, 3));
        assert_eq!(params.checkpoint_at_or_after(2), 511);
        assert_eq!(params.checkpoint_at_or_after(511), 511);
        assert_eq!(params.checkpoint_at_or_after(512), 1023);
        assert_eq!(params.range_at(511), (2, 511));
        assert_eq!(params.range_at(1023), (512, 1023));
        assert_eq!(params.span(4), Some(4096));
        let small = Params {
            fan_out: 2,
            lowest_level: 2,
            rate: 1,
        };
        assert_eq!(small.checkpoint_at_or_after(2), 3);
        assert_eq!(small.range_at(3), (2, 3));
        assert!(Params {
            fan_out: 2,
            lowest_level: 1,
            rate: 1
        }
        .check()
        .is_err());
        assert!(Params {
            fan_out: 3,
            lowest_level: 1,
            rate: 1
        }
        .check()
        .is_ok());
        assert_eq!(
            Params {
                fan_out: 3,
                lowest_level: 1,
                rate: 1
            }
            .range_at(2),
            (2, 2)
        );
    }

    #[test]
    fn the_set_is_a_directory_of_the_ipfs_profile() {
        // Two entries: one of one chunk (a raw link), one of more.
        let small = b"PSSD\x01\x02\0\0\0\x03\0\0\0\0".to_vec();
        let a = made_of_bytes(&small);
        assert_eq!(a.tsize, 14);
        let large = vec![7u8; CHUNK + 5];
        let b = made_of_bytes(&large);
        assert!(b.tsize > b.reference.size);
        assert_eq!(b.reference, state_delta::reference(&large));
        let entries = [
            Entry {
                first: 2,
                last: 3,
                kind: Kind::Base,
                made: a,
                reserved: false,
            },
            Entry {
                first: 4,
                last: 0x1ff,
                kind: Kind::Level(1),
                made: b,
                reserved: true,
            },
        ];
        let directory = set_directory(&entries);
        // link: 0x12 len { 0x0a 36 cid, 0x12 17 name, 0x18 tsize }
        let mut expected = vec![0x12, 2 + 36 + 2 + 17 + 2, 0x0a, 36, 0x01, 0x55, 0x12, 0x20];
        expected.extend_from_slice(&a.reference.id[..]);
        expected.extend_from_slice(&[0x12, 17]);
        expected.extend_from_slice(b"00000002-00000003");
        expected.extend_from_slice(&[0x18, 14]);
        assert_eq!(directory[..expected.len()], expected);
        let rest = &directory[expected.len()..];
        assert_eq!(rest[2..8], [0x0a, 36, 0x01, 0x70, 0x12, 0x20]);
        assert_eq!(&rest[42..59], b"00000004-000001ff");
        assert_eq!(directory[directory.len() - 4..], [0x0a, 0x02, 0x08, 0x01]);
        assert_eq!(set_id(&directory), psibase::sha256(&directory));
    }

    /// An id in the merge state's text, or a kept schedule's, is exactly
    /// the hex this node writes: the same id in the other letter case
    /// names nothing, and a text that has it is refused.
    #[test]
    fn an_id_in_the_other_letter_case_names_nothing() {
        let id: Checksum256 = psibase::sha256(b"a merged delta");
        let written = files_format::hex(&id[..]);
        let other = if written.to_uppercase() != written {
            written.to_uppercase()
        } else {
            written.to_lowercase()
        };
        assert_ne!(other, written);
        assert_eq!(
            files_format::digest_of_hex(&other),
            Some(id).map(Into::into),
            "a reader of hex takes both"
        );
        assert_eq!(id_of_hex(&written), Some(id));
        for word in [
            other.clone(),
            format!("+{}", &written[1..]),
            written[1..].to_string(),
            format!("{written}0"),
            String::new(),
        ] {
            assert_eq!(id_of_hex(&word), None, "{word}");
        }
        let mut schedule = Schedule::new(Params::default());
        schedule.entries.push(Entry {
            first: FIRST_BLOCK,
            last: FIRST_BLOCK + 3,
            kind: Kind::Level(0),
            made: Made {
                reference: StateDeltaRef { id, size: 1000 },
                tsize: 1000,
            },
            reserved: false,
        });
        let text = schedule.to_text();
        assert!(text.contains(&written));
        assert_eq!(Schedule::from_text(&text, |_| None).unwrap(), schedule);
        assert!(
            Schedule::from_text(&text.replace(&written, &other), |_| None).is_err(),
            "an entry whose id is in the other case"
        );
        // A "ready" line of the merge state.
        let ready = |word: &str| {
            let mut merger_ready = Vec::new();
            let line = format!("{text}ready 4 7 {word} 1000 1000\n");
            Schedule::from_text(&line, |words| {
                if words[0] != "ready" || words.len() != 6 {
                    return None;
                }
                merger_ready.push(id_of_hex(words[3])?);
                Some(())
            })
            .map(|_| merger_ready)
        };
        assert_eq!(ready(&written).unwrap(), vec![id]);
        assert!(ready(&other).is_err());
    }
}
