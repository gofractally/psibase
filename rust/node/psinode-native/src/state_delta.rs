//! State deltas: the canonical form, the IPFS file and its id
//! (`doc/consensus/state-deltas.md`; the design is
//! `doc/src/psibase/snapshots.md`, "Proposed: state deltas").
//!
//! A block's delta is, for every row the block wrote in a covered
//! database, the last record written: a put, a remove, or a part (the
//! exclusive-or of the value before the block with the value after). Its
//! bytes are a function of those records only. Its id is the sha256 of the
//! root of the IPFS file of those bytes, and the id and the length of block
//! N's delta are in the header of block N + 1
//! (`BlockHeader::previousDelta`).
//!
//! This module is the bytes and nothing else: no database, no thread.
//! `state_deltas.rs` makes a block's delta from the writes of a block and
//! applies one to a database.
//!
//! The C++ node has its twin. The vectors both nodes read are
//! `doc/consensus/vectors/state-deltas.json`.

use psibase::{DbId, StateDeltaRef};

/// The first four bytes of a delta: `PSSD`.
pub const MAGIC: [u8; 4] = *b"PSSD";
/// The byte after the magic.
pub const VERSION: u8 = 1;

/// The tags of the records.
pub const TAG_END: u8 = 0;
pub const TAG_DATABASE: u8 = 1;
pub const TAG_PUT: u8 = 2;
pub const TAG_REMOVE: u8 = 3;
pub const TAG_PART: u8 = 4;

/// In a part record a run of zero bytes between two changed bytes is
/// written as literal bytes when it is at most this long: a new run costs
/// at least two bytes (its two counts), so a gap of one or two zero bytes
/// is never longer as literals. The rule is fixed, so the bytes of a part
/// record are a function of the two values.
pub const PART_GAP: usize = 2;

/// The number of a database in a delta. The one place the node's
/// databases and the canonical form meet:
///
/// | Number | Database | `DbId` |
/// |---|---|---|
/// | 0 | `native` state | `Native` |
/// | 1 | `service` state | `Service` |
/// | 2 | `events0` | `WriteOnly` |
/// | 3, 4, 5 | `events1`, `events2`, `events3` | `Events1` to `Events3` |
/// | 6 | merkle rows | `MerkleRows` |
///
/// The database records of a delta are in ascending order of these
/// numbers: `native` comes before `service`.
pub const NATIVE: u32 = 0;
pub const SERVICE: u32 = 1;
pub const EVENTS0: u32 = 2;
/// A path to its value's hash: 20 bytes and 20 bytes.
pub const MERKLE_ROWS: u32 = 6;
/// The last number a reader accepts.
pub const LAST_DATABASE: u32 = MERKLE_ROWS;

/// The canonical number of a database of the node. `None`: it is in no delta.
pub fn number_of(db: DbId) -> Option<u32> {
    match db {
        DbId::Native => Some(NATIVE),
        DbId::Service => Some(SERVICE),
        DbId::WriteOnly => Some(EVENTS0),
        DbId::Events1 => Some(EVENTS0 + 1),
        DbId::Events2 => Some(EVENTS0 + 2),
        DbId::Events3 => Some(EVENTS0 + 3),
        DbId::MerkleRows => Some(MERKLE_ROWS),
        _ => None,
    }
}

/// The node's database of a canonical number. `None`: the form does not
/// define it ([`is_defined`]).
pub fn database_of(number: u32) -> Option<DbId> {
    match number {
        NATIVE => Some(DbId::Native),
        SERVICE => Some(DbId::Service),
        EVENTS0 => Some(DbId::WriteOnly),
        3 => Some(DbId::Events1),
        4 => Some(DbId::Events2),
        5 => Some(DbId::Events3),
        MERKLE_ROWS => Some(DbId::MerkleRows),
        _ => None,
    }
}

/// Whether the form defines this number: 0 to 6. A reader refuses a
/// delta with any other.
pub fn is_defined(number: u32) -> bool {
    number <= LAST_DATABASE
}

/// The databases whose writes a block's delta holds: `native`, `service`,
/// the merkle rows
/// and the index threads' `events1` to `events3`, which are state like
/// any other (doc/consensus/state-deltas.md, section 14). `events0` here
/// is the history index, each node's own, and is in no delta.
pub fn is_covered(db: DbId) -> bool {
    matches!(
        db,
        DbId::Service
            | DbId::Native
            | DbId::Events1
            | DbId::Events2
            | DbId::Events3
            | DbId::MerkleRows
    )
}

pub(crate) const NO_ROW: &str = "a database record with no row after it";
pub(crate) const NOT_COVERED: &str = "a database number this version does not define";

/// A length: an unsigned integer, seven bits a byte, the low bits first,
/// the high bit of a byte set when another follows, in its shortest form.
pub fn put_varuint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// The runs of a part record over `xor` (the exclusive-or of the value
/// before and the value after), appended to `out`: a count of zero bytes,
/// a count of literal bytes, the literal bytes; again until every byte of
/// the value is covered.
///
/// * A literal run begins at a byte that is not zero and ends before the
///   first run of more than [`PART_GAP`] zero bytes, or before the zero
///   bytes the value ends with.
/// * Only the first run may have a zero count of 0 and only the last a
///   literal count of 0 (the value ends with zero bytes).
/// * A value of no bytes has no runs.
pub fn put_part_runs(out: &mut Vec<u8>, xor: impl Fn(usize) -> u8, len: usize) {
    let mut at = 0;
    while at < len {
        let zeros_from = at;
        while at < len && xor(at) == 0 {
            at += 1;
        }
        put_varuint(out, (at - zeros_from) as u64);
        // The literal run: to the last changed byte before a long gap.
        let literal_from = at;
        let mut end = at;
        let mut scan = at;
        while scan < len {
            if xor(scan) != 0 {
                scan += 1;
                end = scan;
            } else {
                let gap_from = scan;
                while scan < len && xor(scan) == 0 {
                    scan += 1;
                }
                if scan == len || scan - gap_from > PART_GAP {
                    break;
                }
            }
        }
        put_varuint(out, (end - literal_from) as u64);
        out.extend((literal_from..end).map(&xor));
        at = end;
    }
}

/// What a block did to one row, as the delta thread knows it when the
/// block is closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change<'a> {
    pub key: &'a [u8],
    /// The value before the block. `None`: the row was not there.
    pub before: Option<&'a [u8]>,
    /// The last value written in the block. `None`: the row was removed.
    pub after: Option<&'a [u8]>,
}

/// Writes canonical bytes. The caller gives the databases in ascending
/// order of their numbers and the rows of each in ascending order of their
/// keys (compared as unsigned bytes); both are checked.
pub struct Writer {
    out: Vec<u8>,
    database: Option<u32>,
    last_key: Option<Vec<u8>>,
    /// Records written, by kind: put, remove, part.
    pub counts: [u64; 3],
}

impl Writer {
    pub fn new(first_block: u32, last_block: u32) -> Writer {
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC);
        out.push(VERSION);
        out.extend_from_slice(&first_block.to_le_bytes());
        out.extend_from_slice(&last_block.to_le_bytes());
        Writer {
            out,
            database: None,
            last_key: None,
            counts: [0; 3],
        }
    }

    fn row(&mut self, database: u32, key: &[u8]) {
        match self.database {
            Some(current) if current == database => {
                assert!(
                    self.last_key.as_deref().is_none_or(|last| last < key),
                    "the rows of a database are in ascending order of their keys, each once"
                );
            }
            current => {
                assert!(
                    current.is_none_or(|c| c < database),
                    "the databases are in ascending order"
                );
                self.out.push(TAG_DATABASE);
                self.out.extend_from_slice(&database.to_le_bytes());
                self.database = Some(database);
            }
        }
        self.last_key = Some(key.to_vec());
    }

    fn key(&mut self, tag: u8, key: &[u8]) {
        self.out.push(tag);
        put_varuint(&mut self.out, key.len() as u64);
        self.out.extend_from_slice(key);
    }

    /// The record of one row of a block's delta: a remove if the row was
    /// removed (also if it was not there before the block); a part if the
    /// row was there before, its length did not change and the part record
    /// is shorter than the put record; a put otherwise. A row written with
    /// the value it already had is a record like any other.
    pub fn change(&mut self, database: u32, change: &Change) {
        self.row(database, change.key);
        let Some(after) = change.after else {
            self.key(TAG_REMOVE, change.key);
            self.counts[1] += 1;
            return;
        };
        if let Some(before) = change.before {
            if before.len() == after.len() {
                // The two records differ only after the value's length:
                // the runs against the value.
                let mut runs = Vec::new();
                put_part_runs(&mut runs, |i| before[i] ^ after[i], after.len());
                if runs.len() < after.len() {
                    self.key(TAG_PART, change.key);
                    put_varuint(&mut self.out, after.len() as u64);
                    self.out.extend_from_slice(&runs);
                    self.counts[2] += 1;
                    return;
                }
            }
        }
        self.key(TAG_PUT, change.key);
        put_varuint(&mut self.out, after.len() as u64);
        self.out.extend_from_slice(after);
        self.counts[0] += 1;
    }

    /// A put record, whatever the row was before.
    pub fn put(&mut self, database: u32, key: &[u8], value: &[u8]) {
        self.row(database, key);
        self.key(TAG_PUT, key);
        put_varuint(&mut self.out, value.len() as u64);
        self.out.extend_from_slice(value);
        self.counts[0] += 1;
    }

    /// A remove record.
    pub fn remove(&mut self, database: u32, key: &[u8]) {
        self.row(database, key);
        self.key(TAG_REMOVE, key);
        self.counts[1] += 1;
    }

    /// A part record of this exclusive-or, whatever its length beside the
    /// put's: what a merge writes (`state_delta_merge.rs`).
    pub fn part(&mut self, database: u32, key: &[u8], xor: &[u8]) {
        self.row(database, key);
        self.key(TAG_PART, key);
        put_varuint(&mut self.out, xor.len() as u64);
        put_part_runs(&mut self.out, |i| xor[i], xor.len());
        self.counts[2] += 1;
    }

    /// A part record with these bytes after the value's length, as they
    /// are (for tests of runs that the run rule would not write).
    pub fn part_with_runs(&mut self, database: u32, key: &[u8], len: usize, runs: &[u8]) {
        self.row(database, key);
        self.key(TAG_PART, key);
        put_varuint(&mut self.out, len as u64);
        self.out.extend_from_slice(runs);
        self.counts[2] += 1;
    }

    /// The canonical bytes.
    pub fn finish(mut self) -> Vec<u8> {
        self.out.push(TAG_END);
        self.out
    }
}

/// One record of a delta, as it is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Record<'a> {
    Put {
        database: u32,
        key: &'a [u8],
        value: &'a [u8],
    },
    Remove {
        database: u32,
        key: &'a [u8],
    },
    /// `runs`: the bytes after the value's length ([`apply_part`]).
    Part {
        database: u32,
        key: &'a [u8],
        len: usize,
        runs: &'a [u8],
    },
}

/// Why bytes are not a delta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Malformed(pub &'static str);

impl std::fmt::Display for Malformed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "state delta: {}", self.0)
    }
}
impl std::error::Error for Malformed {}

pub(crate) struct Input<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) at: usize,
}

impl<'a> Input<'a> {
    pub(crate) fn take(&mut self, n: usize) -> Result<&'a [u8], Malformed> {
        if self.bytes.len() - self.at < n {
            return Err(Malformed("the bytes end inside a record"));
        }
        let out = &self.bytes[self.at..self.at + n];
        self.at += n;
        Ok(out)
    }
    pub(crate) fn byte(&mut self) -> Result<u8, Malformed> {
        Ok(self.take(1)?[0])
    }
    pub(crate) fn u32(&mut self) -> Result<u32, Malformed> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().expect("four bytes"),
        ))
    }
    pub(crate) fn varuint(&mut self) -> Result<u64, Malformed> {
        let mut v = 0u64;
        let mut shift = 0;
        loop {
            let b = self.byte()?;
            if shift == 63 && b > 1 {
                return Err(Malformed("a length does not fit 64 bits"));
            }
            v |= ((b & 0x7f) as u64) << shift;
            if b & 0x80 == 0 {
                if b == 0 && shift != 0 {
                    return Err(Malformed("a length is not in its shortest form"));
                }
                return Ok(v);
            }
            shift += 7;
            if shift > 63 {
                return Err(Malformed("a length does not fit 64 bits"));
            }
        }
    }
    pub(crate) fn length(&mut self) -> Result<usize, Malformed> {
        let v = self.varuint()?;
        if v > u32::MAX as u64 {
            return Err(Malformed("a length is longer than any row"));
        }
        Ok(v as usize)
    }
}

/// Reads the runs of a part record of a value of `len` bytes and calls
/// `literal(position, bytes)` for each literal run. Returns the bytes read.
pub(crate) fn read_runs<'a>(
    input: &mut Input<'a>,
    len: usize,
    mut literal: impl FnMut(usize, &'a [u8]),
) -> Result<(), Malformed> {
    let mut at = 0usize;
    let mut first = true;
    while at < len {
        let zeros = input.length()?;
        if zeros == 0 && !first {
            return Err(Malformed(
                "only the first run of a part record may begin with no zero bytes",
            ));
        }
        first = false;
        at = at
            .checked_add(zeros)
            .filter(|at| *at <= len)
            .ok_or(Malformed(
                "the runs of a part record pass the end of the value",
            ))?;
        let count = input.length()?;
        if count == 0 && at != len {
            return Err(Malformed(
                "only the last run of a part record may have no literal bytes",
            ));
        }
        if count > len - at {
            return Err(Malformed(
                "the runs of a part record pass the end of the value",
            ));
        }
        literal(at, input.take(count)?);
        at += count;
    }
    Ok(())
}

/// A delta's range and its records, in order. Checks the form: the magic,
/// the version, the order of the databases and of the keys, the runs of
/// every part record, and that nothing follows the end.
pub struct Reader<'a> {
    input: Input<'a>,
    pub first_block: u32,
    pub last_block: u32,
    database: Option<u32>,
    last_key: Option<&'a [u8]>,
    /// A database record was read and no row of it yet.
    no_row: bool,
    done: bool,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Result<Reader<'a>, Malformed> {
        let mut input = Input { bytes, at: 0 };
        if input.take(4)? != MAGIC {
            return Err(Malformed("not a state delta"));
        }
        if input.byte()? != VERSION {
            return Err(Malformed("a version this node does not read"));
        }
        let first_block = input.u32()?;
        let last_block = input.u32()?;
        if first_block > last_block {
            return Err(Malformed("the range ends before it begins"));
        }
        Ok(Reader {
            input,
            first_block,
            last_block,
            database: None,
            last_key: None,
            no_row: false,
            done: false,
        })
    }

    fn row_key(&mut self) -> Result<(u32, &'a [u8]), Malformed> {
        let Some(database) = self.database else {
            return Err(Malformed("a row before any database"));
        };
        let len = self.input.length()?;
        let key = self.input.take(len)?;
        if self.last_key.is_some_and(|last| last >= key) {
            return Err(Malformed(
                "the rows of a database are not in ascending order of their keys",
            ));
        }
        self.last_key = Some(key);
        self.no_row = false;
        Ok((database, key))
    }

    /// The next record. `None`: the end, and nothing follows it.
    pub fn next(&mut self) -> Result<Option<Record<'a>>, Malformed> {
        if self.done {
            return Ok(None);
        }
        loop {
            match self.input.byte()? {
                TAG_END => {
                    if self.no_row {
                        return Err(Malformed(NO_ROW));
                    }
                    if self.input.at != self.input.bytes.len() {
                        return Err(Malformed("bytes after the end"));
                    }
                    self.done = true;
                    return Ok(None);
                }
                TAG_DATABASE => {
                    let database = self.input.u32()?;
                    if self.no_row {
                        return Err(Malformed(NO_ROW));
                    }
                    if !is_defined(database) {
                        return Err(Malformed(NOT_COVERED));
                    }
                    if self.database.is_some_and(|d| d >= database) {
                        return Err(Malformed("the databases are not in ascending order"));
                    }
                    self.no_row = true;
                    self.database = Some(database);
                    self.last_key = None;
                }
                TAG_PUT => {
                    let (database, key) = self.row_key()?;
                    let len = self.input.length()?;
                    let value = self.input.take(len)?;
                    return Ok(Some(Record::Put {
                        database,
                        key,
                        value,
                    }));
                }
                TAG_REMOVE => {
                    let (database, key) = self.row_key()?;
                    return Ok(Some(Record::Remove { database, key }));
                }
                TAG_PART => {
                    let (database, key) = self.row_key()?;
                    let len = self.input.length()?;
                    let from = self.input.at;
                    read_runs(&mut self.input, len, |_, _| {})?;
                    let runs = &self.input.bytes[from..self.input.at];
                    return Ok(Some(Record::Part {
                        database,
                        key,
                        len,
                        runs,
                    }));
                }
                _ => return Err(Malformed("a record of a kind this node does not read")),
            }
        }
    }
}

/// The value after, from the value before and the runs of a part record
/// ([`Record::Part`], which [`Reader`] has checked): the literal bytes
/// exclusive-ored in at their places.
pub fn apply_part(before: &[u8], len: usize, runs: &[u8]) -> Result<Vec<u8>, Malformed> {
    if before.len() != len {
        return Err(Malformed(
            "a part record of a row whose value has another length",
        ));
    }
    let mut value = before.to_vec();
    let mut input = Input { bytes: runs, at: 0 };
    read_runs(&mut input, len, |at, literal| {
        for (to, from) in value[at..at + literal.len()].iter_mut().zip(literal) {
            *to ^= from;
        }
    })?;
    Ok(value)
}

// ---- the IPFS file and its id --------------------------------------------
//
// The same file as the `ipfs` service stores: the IPFS profile
// unixfs-v1-2025 (CIDv1, sha2-256, raw leaves, chunks of 1 MiB, a balanced
// dag-pb UnixFS file of at most 1,024 links a node). The builder is the
// service's own (`psibase::files_format`, which is
// `packages/user/Ipfs/core`), held to `packages/user/Ipfs/vectors`.

use psibase::files_format;

/// A block of the file is at most this many bytes; every block but the
/// last is exactly this many.
pub const CHUNK: usize = files_format::CHUNK;

/// The sha256 and the length of each block of the file of `bytes`.
pub fn chunks_of(bytes: &[u8]) -> Vec<(files_format::Digest, u32)> {
    if bytes.is_empty() {
        return vec![(psibase::sha256(&[]).into(), 0)];
    }
    bytes
        .chunks(CHUNK)
        .map(|c| (psibase::sha256(c).into(), c.len() as u32))
        .collect()
}

/// What names a delta of these canonical bytes: the sha256 of the root of
/// their IPFS file, and their length. A delta of 1 MiB or less is one
/// block, and its id is the sha256 of its bytes.
pub fn reference(bytes: &[u8]) -> StateDeltaRef {
    StateDeltaRef {
        id: files_format::build_tree(&chunks_of(bytes)).0.digest.into(),
        size: bytes.len() as u64,
    }
}

/// The content id of a delta as IPFS tools write it (CIDv1, base32 lower
/// case): what a plain IPFS client asks for. The codec follows from the
/// size: a delta of one block is a raw leaf, a larger one a dag-pb node.
pub fn cid_text(reference: &StateDeltaRef) -> String {
    if reference.size as usize <= CHUNK {
        files_format::Cid::raw(reference.id.into()).to_string()
    } else {
        files_format::Cid::node(reference.id.into()).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }
    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len() / 2)
            .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    /// The inputs of `packages/user/Ipfs/vectors/vectors.json`.
    fn pattern(size: usize) -> Vec<u8> {
        (0..size)
            .map(|i| ((i as u32).wrapping_mul(0x9e37_79b1) >> 24) as u8)
            .collect()
    }

    /// The file's id is the content id kubo and ipfs-unixfs-importer
    /// compute: the vectors the `ipfs` service is held to, up to one
    /// node here.
    #[test]
    fn the_id_is_the_content_id_the_ipfs_tools_compute() {
        let text = include_str!("../../../../packages/user/Ipfs/vectors/vectors.json");
        let vectors: serde_json::Value = serde_json::from_str(text).unwrap();
        let mut checked = 0;
        for case in vectors["vectors"].as_array().unwrap() {
            let size = case["size"].as_u64().unwrap() as usize;
            // (175 MiB: one node of 175 links, the first size whose id is
            // not what it was at 174 links a node. The sizes of two levels
            // are over a GiB: they are the builder's own crate's tests.)
            if size > 6 << 20 && size != 183_500_800 {
                continue;
            }
            let bytes = pattern(size);
            let reference = reference(&bytes);
            assert_eq!(
                cid_text(&reference),
                case["cid"].as_str().unwrap(),
                "{size} bytes"
            );
            assert_eq!(reference.size, size as u64);
            if case["chunks"].as_u64().unwrap() == 1 {
                assert_eq!(hex(&reference.id[..]), case["sha256"].as_str().unwrap());
            }
            checked += 1;
        }
        assert!(checked >= 9, "{checked}");
    }

    fn runs_of(before: &[u8], after: &[u8]) -> Vec<u8> {
        let mut runs = Vec::new();
        put_part_runs(&mut runs, |i| before[i] ^ after[i], after.len());
        runs
    }

    #[test]
    fn the_runs_of_a_part_record() {
        // nothing changed: one run of zero bytes with no literal
        assert_eq!(runs_of(&[7; 5], &[7; 5]), [5, 0]);
        // no bytes: no runs
        assert_eq!(runs_of(&[], &[]), [] as [u8; 0]);
        // the first byte: no zero bytes before it, then the rest
        assert_eq!(runs_of(&[1, 0, 0, 0, 0], &[3, 0, 0, 0, 0]), [0, 1, 2, 4, 0]);
        // the last byte
        assert_eq!(runs_of(&[0, 0, 0, 0, 1], &[0, 0, 0, 0, 3]), [4, 1, 2]);
        // a gap of two zero bytes stays in the literal run, one of three ends it
        assert_eq!(
            runs_of(&[0; 6], &[1, 0, 0, 1, 0, 0]),
            [0, 4, 1, 0, 0, 1, 2, 0]
        );
        assert_eq!(
            runs_of(&[0; 6], &[1, 0, 0, 0, 1, 0]),
            [0, 1, 1, 3, 1, 1, 1, 0]
        );
        // a count of 128 or more takes two bytes
        let mut after = vec![0u8; 300];
        after[299] = 9;
        assert_eq!(runs_of(&vec![0u8; 300], &after), [0xab, 0x02, 1, 9]);
    }

    #[test]
    fn a_part_record_is_used_only_when_it_is_shorter_than_the_put() {
        let delta = |before: Option<&[u8]>, after: Option<&[u8]>| {
            let mut writer = Writer::new(5, 5);
            writer.change(
                0,
                &Change {
                    key: b"k",
                    before,
                    after,
                },
            );
            let counts = writer.counts;
            (writer.finish()[13..].to_vec(), counts)
        };
        // a balance that changes in a larger row: a part
        let before = [9u8; 16];
        let mut after = before;
        after[3] = 8;
        let (bytes, counts) = delta(Some(&before), Some(&after));
        assert_eq!(counts, [0, 0, 1]);
        assert_eq!(bytes, [1, 0, 0, 0, 0, 4, 1, b'k', 16, 3, 1, 1, 12, 0, 0]);
        // every byte changed: the runs are longer than the value, a put
        let (bytes, counts) = delta(Some(&[1, 2, 3]), Some(&[4, 5, 6]));
        assert_eq!(counts, [1, 0, 0]);
        assert_eq!(bytes, [1, 0, 0, 0, 0, 2, 1, b'k', 3, 4, 5, 6, 0]);
        // as long as the put (two bytes of runs, two of value): a put
        let (_, counts) = delta(Some(&[1, 2]), Some(&[1, 2]));
        assert_eq!(counts, [1, 0, 0]);
        // the same value, three bytes: the part is shorter
        let (bytes, counts) = delta(Some(&[1, 2, 3]), Some(&[1, 2, 3]));
        assert_eq!(counts, [0, 0, 1]);
        assert_eq!(bytes, [1, 0, 0, 0, 0, 4, 1, b'k', 3, 3, 0, 0]);
        // an empty value over an empty value: a put (the part is not shorter)
        let (bytes, counts) = delta(Some(&[]), Some(&[]));
        assert_eq!(counts, [1, 0, 0]);
        assert_eq!(bytes, [1, 0, 0, 0, 0, 2, 1, b'k', 0, 0]);
        // another length: a put
        let (_, counts) = delta(Some(&[0; 40]), Some(&[0; 41]));
        assert_eq!(counts, [1, 0, 0]);
        // not there before: a put
        let (_, counts) = delta(None, Some(&[0; 40]));
        assert_eq!(counts, [1, 0, 0]);
        // removed, there before or not: a remove
        for before in [None, Some(&[1u8, 2][..])] {
            let (bytes, counts) = delta(before, None);
            assert_eq!(counts, [0, 1, 0]);
            assert_eq!(bytes, [1, 0, 0, 0, 0, 3, 1, b'k', 0]);
        }
    }

    #[test]
    fn an_empty_delta() {
        let bytes = Writer::new(7, 7).finish();
        assert_eq!(
            bytes,
            [b'P', b'S', b'S', b'D', 1, 7, 0, 0, 0, 7, 0, 0, 0, 0]
        );
        let mut reader = Reader::new(&bytes).unwrap();
        assert_eq!((reader.first_block, reader.last_block), (7, 7));
        assert_eq!(reader.next(), Ok(None));
        assert_eq!(
            hex(&reference(&bytes).id[..]),
            hex(&psibase::sha256(&bytes)[..])
        );
    }

    #[test]
    #[should_panic(expected = "ascending order of their keys")]
    fn the_writer_refuses_keys_out_of_order() {
        let mut writer = Writer::new(2, 2);
        writer.change(
            0,
            &Change {
                key: b"b",
                before: None,
                after: None,
            },
        );
        writer.change(
            0,
            &Change {
                key: b"a",
                before: None,
                after: None,
            },
        );
    }

    #[test]
    #[should_panic(expected = "databases are in ascending order")]
    fn the_writer_refuses_databases_out_of_order() {
        let mut writer = Writer::new(2, 2);
        writer.change(
            2,
            &Change {
                key: b"b",
                before: None,
                after: None,
            },
        );
        writer.change(
            0,
            &Change {
                key: b"a",
                before: None,
                after: None,
            },
        );
    }

    #[test]
    fn what_is_not_a_delta_is_refused() {
        let read_all = |bytes: &[u8]| -> Result<usize, Malformed> {
            let mut reader = Reader::new(bytes)?;
            let mut n = 0;
            while reader.next()?.is_some() {
                n += 1;
            }
            Ok(n)
        };
        let head = [b'P', b'S', b'S', b'D', 1, 2, 0, 0, 0, 2, 0, 0, 0];
        let with = |tail: &[u8]| [&head[..], tail].concat();
        assert_eq!(read_all(&with(&[0])), Ok(0));
        assert!(read_all(&with(&[])).is_err(), "no end");
        assert!(read_all(&with(&[0, 0])).is_err(), "bytes after the end");
        assert!(
            read_all(&with(&[2, 1, b'k', 0, 0])).is_err(),
            "a row before a database"
        );
        assert_eq!(
            read_all(&with(&[1, 0, 0, 0, 0, 2, 1, b'a', 0, 3, 1, b'b', 0])),
            Ok(2)
        );
        assert!(
            read_all(&with(&[1, 0, 0, 0, 0, 2, 1, b'b', 0, 3, 1, b'a', 0])).is_err(),
            "keys out of order"
        );
        assert!(
            read_all(&with(&[1, 0, 0, 0, 0, 2, 1, b'a', 0, 3, 1, b'a', 0])).is_err(),
            "a key twice"
        );
        assert!(
            read_all(&with(&[1, 2, 0, 0, 0, 1, 0, 0, 0, 0, 0])).is_err(),
            "databases out of order"
        );
        assert!(
            read_all(&with(&[1, 0, 0, 0, 0, 2, 0x81, 0, 0])).is_err(),
            "a length not in its shortest form"
        );
        assert!(
            read_all(&with(&[1, 0, 0, 0, 0, 4, 1, b'a', 3, 2, 0, 0])).is_err(),
            "runs that stop short"
        );
        assert!(
            read_all(&with(&[1, 0, 0, 0, 0, 4, 1, b'a', 3, 1, 3, 1, 1, 1, 0])).is_err(),
            "runs that pass the end"
        );
        assert!(
            read_all(&with(&[1, 0, 0, 0, 0, 9, 0])).is_err(),
            "an unknown record"
        );
        assert!(
            read_all(&with(&[1, 0, 0, 0, 0, 0])).is_err(),
            "a database record with no row"
        );
        assert!(
            read_all(&with(&[1, 0, 0, 0, 0, 1, 2, 0, 0, 0, 2, 1, b'a', 0, 0])).is_err(),
            "a database record with no row"
        );
        assert!(
            read_all(&with(&[1, 7, 0, 0, 0, 2, 1, b'a', 0, 0])).is_err(),
            "a database number that is not defined"
        );
        assert_eq!(
            read_all(&with(&[
                1, 0, 0, 0, 0, 2, 1, b'a', 0, 1, 1, 0, 0, 0, 2, 1, b'a', 0, 1, 5, 0, 0, 0, 3, 1,
                b'a', 0
            ])),
            Ok(3)
        );
        assert_eq!(
            (
                number_of(DbId::Native),
                number_of(DbId::Service),
                number_of(DbId::WriteOnly),
                number_of(DbId::BlockLog)
            ),
            (Some(0), Some(1), Some(2), None)
        );
        assert_eq!(
            [DbId::Events1, DbId::Events2, DbId::Events3].map(number_of),
            [Some(3), Some(4), Some(5)]
        );
        // The node's record databases (96 to 99, LIGHT-RECORDS.md) are
        // in no delta, and no number of the form is theirs.
        for db in [
            DbId::BlockConfirm,
            DbId::ProducerChange,
            DbId::FirstBlock,
            DbId::DeltaReveal,
        ] {
            assert_eq!(number_of(db), None);
            assert!(!is_covered(db));
            assert!(!is_defined(db as u32) && database_of(db as u32).is_none());
        }
        // Nor are the node's own databases, the block log and the block
        // proofs: a delta from a peer cannot name them (no number of the
        // form is theirs, and a reader refuses a number that is not
        // defined, 65 with the rest).
        for db in [
            DbId::NativeSubjective,
            DbId::Subjective,
            DbId::BlockLog,
            DbId::BlockProof,
            DbId::PrevAuthServices,
        ] {
            assert_eq!(number_of(db), None);
            assert!(!is_covered(db));
            assert!((0..=LAST_DATABASE).all(|n| database_of(n) != Some(db)));
        }
        assert!(!is_defined(DbId::NativeSubjective as u32));
        assert!(
            read_all(&with(&[1, 65, 0, 0, 0, 2, 1, b'a', 0, 0])).is_err(),
            "the node's own database"
        );
        for n in 0..8 {
            assert_eq!(is_defined(n), n <= 6);
            assert_eq!(database_of(n).and_then(number_of), (n <= 6).then_some(n));
            // `events0` (2) is defined and in no block's delta
            assert_eq!(database_of(n).is_some_and(is_covered), n <= 6 && n != 2);
        }
        assert_eq!(read_all(&with(&[1, 2, 0, 0, 0, 2, 1, b'a', 0, 0])), Ok(1));
        let mut other = with(&[0]);
        other[4] = 2;
        assert!(read_all(&other).is_err(), "another version");
    }

    /// `doc/consensus/vectors/state-deltas.json`: for each case the rows of
    /// each database before the block, the rows after, the canonical bytes
    /// and what names them. Read both ways: the writer makes the bytes from
    /// the changes, and applying the bytes to the rows before gives the
    /// rows after. `PSIBASE_WRITE_STATE_DELTA_VECTORS=1` writes the file
    /// from the cases below.
    #[test]
    fn the_vectors() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../doc/consensus/vectors/state-deltas.json"
        );
        if std::env::var_os("PSIBASE_WRITE_STATE_DELTA_VECTORS").is_some() {
            std::fs::write(path, make_vectors()).unwrap();
        }
        let text = std::fs::read_to_string(path).expect("doc/consensus/vectors/state-deltas.json");
        assert_eq!(
            text,
            make_vectors(),
            "the file is what the cases below make"
        );
        let file: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(file["magic"].as_str().unwrap(), hex(&MAGIC));
        let cases = file["vectors"].as_array().unwrap();
        assert!(cases.len() >= 8);
        for case in cases {
            let name = case["name"].as_str().unwrap();
            let block = case["block"].as_u64().unwrap() as u32;
            let mut writer = Writer::new(block, block);
            // the rows after, by applying the delta to the rows before
            let mut state: std::collections::BTreeMap<(u32, Vec<u8>), Vec<u8>> = Default::default();
            for change in case["changes"].as_array().unwrap() {
                let database = change["database"].as_u64().unwrap() as u32;
                let key = unhex(change["key"].as_str().unwrap());
                let before = change["before"].as_str().map(unhex);
                let after = change["after"].as_str().map(unhex);
                writer.change(
                    database,
                    &Change {
                        key: &key,
                        before: before.as_deref(),
                        after: after.as_deref(),
                    },
                );
                if let Some(before) = before {
                    state.insert((database, key), before);
                }
            }
            let bytes = writer.finish();
            assert_eq!(hex(&bytes), case["delta"].as_str().unwrap(), "{name}");
            let reference = reference(&bytes);
            assert_eq!(
                hex(&reference.id[..]),
                case["id"].as_str().unwrap(),
                "{name}"
            );
            assert_eq!(reference.size, case["size"].as_u64().unwrap(), "{name}");
            assert_eq!(
                cid_text(&reference),
                case["cid"].as_str().unwrap(),
                "{name}"
            );
            let mut reader = Reader::new(&bytes).unwrap();
            let mut kinds = Vec::new();
            while let Some(record) = reader.next().unwrap() {
                match record {
                    Record::Put {
                        database,
                        key,
                        value,
                    } => {
                        kinds.push("put");
                        state.insert((database, key.to_vec()), value.to_vec());
                    }
                    Record::Remove { database, key } => {
                        kinds.push("remove");
                        state.remove(&(database, key.to_vec()));
                    }
                    Record::Part {
                        database,
                        key,
                        len,
                        runs,
                    } => {
                        kinds.push("part");
                        let row = state
                            .get_mut(&(database, key.to_vec()))
                            .expect("a part of a row that is there");
                        *row = apply_part(row, len, runs).unwrap();
                    }
                }
            }
            let expected: Vec<&str> = case["records"]
                .as_array()
                .unwrap()
                .iter()
                .map(|k| k.as_str().unwrap())
                .collect();
            assert_eq!(kinds, expected, "{name}");
            for change in case["changes"].as_array().unwrap() {
                let database = change["database"].as_u64().unwrap() as u32;
                let key = unhex(change["key"].as_str().unwrap());
                assert_eq!(
                    state.get(&(database, key)).cloned(),
                    change["after"].as_str().map(unhex),
                    "{name}"
                );
            }
        }
        // Deltas a node refuses to apply (`state_deltas::apply`; the test
        // `a_delta_with_events0_is_refused_when_applied` of
        // `tests/state_deltas.rs` applies each to a store). Here: their
        // form is right, a reader reads them to the end, and they hold a
        // record of a database that is defined and not covered.
        let refused = file["refusedWhenApplied"].as_array().unwrap();
        assert!(refused.len() >= 4);
        for case in refused {
            let name = case["name"].as_str().unwrap();
            assert_eq!(case["applied"].as_str().unwrap(), "refused", "{name}");
            let bytes = unhex(case["delta"].as_str().unwrap());
            let mut reader = Reader::new(&bytes).unwrap();
            let mut not_covered = 0;
            while let Some(record) = reader.next().unwrap() {
                let database = match record {
                    Record::Put { database, .. }
                    | Record::Remove { database, .. }
                    | Record::Part { database, .. } => database,
                };
                assert!(is_defined(database), "{name}");
                if !database_of(database).is_some_and(is_covered) {
                    assert_eq!(database, EVENTS0, "{name}");
                    not_covered += 1;
                }
            }
            assert!(not_covered > 0, "{name}");
        }
        // No case of the other list has such a record.
        for case in cases {
            for change in case["changes"].as_array().unwrap() {
                assert_ne!(change["database"].as_u64().unwrap() as u32, EVENTS0);
            }
        }
    }

    type Row = (u32, Vec<u8>, Option<Vec<u8>>, Option<Vec<u8>>);

    fn make_vectors() -> String {
        let row = |database: u32, key: &[u8], before: Option<&[u8]>, after: Option<&[u8]>| -> Row {
            (
                database,
                key.to_vec(),
                before.map(<[u8]>::to_vec),
                after.map(<[u8]>::to_vec),
            )
        };
        let balance_before = [0x40, 0x42, 0x0f, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
        let mut balance_after = balance_before;
        balance_after[0] = 0x3f;
        let big_before = pattern(3000);
        let mut big_after = big_before.clone();
        big_after[0] ^= 0xff;
        big_after[1500] ^= 1;
        big_after[1502] ^= 1;
        big_after[1506] ^= 1;
        big_after[2999] ^= 0x80;
        let cases: Vec<(&str, u32, Vec<Row>)> = vec![
            ("empty", 2, vec![]),
            (
                "put: a row that was not there",
                3,
                vec![row(SERVICE, b"key", None, Some(b"value"))],
            ),
            (
                "remove: a row that was there",
                4,
                vec![row(SERVICE, b"key", Some(b"value"), None)],
            ),
            (
                "remove: a row made and removed in the block",
                5,
                vec![row(SERVICE, b"key", None, None)],
            ),
            (
                "part: one byte of sixteen",
                6,
                vec![row(
                    SERVICE,
                    b"balance",
                    Some(&balance_before),
                    Some(&balance_after),
                )],
            ),
            (
                "part: a row written with the value it had",
                7,
                vec![row(
                    NATIVE,
                    b"same",
                    Some(&balance_before),
                    Some(&balance_before),
                )],
            ),
            (
                "put: every byte changed, the part would be longer",
                8,
                vec![row(
                    SERVICE,
                    b"k",
                    Some(&[1, 2, 3, 4]),
                    Some(&[0xfe, 0xfd, 0xfc, 0xfb]),
                )],
            ),
            (
                "put: the part would be as long as the put",
                9,
                vec![row(SERVICE, b"k", Some(&[1, 2]), Some(&[1, 2]))],
            ),
            (
                "put: the length changed",
                10,
                vec![row(SERVICE, b"k", Some(&[0; 20]), Some(&[0; 21]))],
            ),
            (
                "put: an empty value over an empty value",
                11,
                vec![row(SERVICE, b"k", Some(&[]), Some(&[]))],
            ),
            (
                "part: gaps of two and of three zero bytes, counts of two bytes",
                12,
                vec![row(SERVICE, b"big", Some(&big_before), Some(&big_after))],
            ),
            (
                "order: native (0) before service (1), keys as unsigned bytes, the empty key first",
                13,
                vec![
                    row(NATIVE, &[0x01], None, Some(b"native")),
                    row(SERVICE, b"", None, Some(b"empty key")),
                    row(SERVICE, &[0], None, Some(b"zero")),
                    row(SERVICE, &[0, 0], Some(b"x"), None),
                    row(SERVICE, &[0x7f], None, Some(b"")),
                    row(
                        SERVICE,
                        &[0x80],
                        Some(&balance_before),
                        Some(&balance_after),
                    ),
                    row(SERVICE, &[0xff, 0xff], None, Some(b"last")),
                ],
            ),
        ];
        let mut out = String::new();
        out.push_str("{\n");
        out.push_str("  \"definition\": \"doc/consensus/state-deltas.md\",\n");
        out.push_str(&format!("  \"magic\": \"{}\",\n", hex(&MAGIC)));
        out.push_str(&format!("  \"version\": {VERSION},\n"));
        out.push_str("  \"note\": \"bytes are lower-case hex; database is the number in the delta: 0 native, 1 service, 2 to 5 events0 to events3, 6 the merkle rows; a row with before null was not there before the block, with after null it was removed; changes are in the order of the delta. refusedWhenApplied: deltas whose form is right (a reader reads them to the end; a merge takes them as any other) and that a node refuses to apply to its state, at the first record of database 2: events0 is each node's own history index and no part of the chain's state (section 14)\",\n");
        out.push_str("  \"vectors\": [\n");
        let opt = |v: &Option<Vec<u8>>| {
            v.as_ref()
                .map_or("null".to_string(), |v| format!("\"{}\"", hex(v)))
        };
        for (i, (name, block, rows)) in cases.iter().enumerate() {
            let mut writer = Writer::new(*block, *block);
            for (database, key, before, after) in rows {
                writer.change(
                    *database,
                    &Change {
                        key,
                        before: before.as_deref(),
                        after: after.as_deref(),
                    },
                );
            }
            let bytes = writer.finish();
            let mut reader = Reader::new(&bytes).unwrap();
            let mut kinds = Vec::new();
            while let Some(record) = reader.next().unwrap() {
                kinds.push(match record {
                    Record::Put { .. } => "\"put\"",
                    Record::Remove { .. } => "\"remove\"",
                    Record::Part { .. } => "\"part\"",
                });
            }
            let reference = reference(&bytes);
            out.push_str("    {\n");
            out.push_str(&format!("      \"name\": \"{name}\",\n"));
            out.push_str(&format!("      \"block\": {block},\n"));
            out.push_str("      \"changes\": [");
            for (j, (database, key, before, after)) in rows.iter().enumerate() {
                out.push_str(if j == 0 { "\n" } else { ",\n" });
                out.push_str(&format!(
                    "        {{\"database\": {database}, \"key\": \"{}\", \"before\": {}, \"after\": {}}}",
                    hex(key),
                    opt(before),
                    opt(after)
                ));
            }
            out.push_str(if rows.is_empty() {
                "],\n"
            } else {
                "\n      ],\n"
            });
            out.push_str(&format!("      \"records\": [{}],\n", kinds.join(", ")));
            out.push_str(&format!("      \"delta\": \"{}\",\n", hex(&bytes)));
            out.push_str(&format!("      \"size\": {},\n", reference.size));
            out.push_str(&format!("      \"id\": \"{}\",\n", hex(&reference.id[..])));
            out.push_str(&format!("      \"cid\": \"{}\"\n", cid_text(&reference)));
            out.push_str(if i + 1 == cases.len() {
                "    }\n"
            } else {
                "    },\n"
            });
        }
        out.push_str("  ],\n");
        // Deltas whose form is right and that a node refuses to apply:
        // database 2 (`events0`) is defined by the form and is no part of
        // the chain's state (section 14, rule 1).
        let refused: Vec<(&str, u32, Vec<Row>)> = vec![
            (
                "refused when applied: a put to events0 (2)",
                20,
                vec![row(EVENTS0, b"e", None, Some(b"event"))],
            ),
            (
                "refused when applied: a remove from events0 (2)",
                21,
                vec![row(EVENTS0, b"e", Some(b"event"), None)],
            ),
            (
                "refused when applied: a part of a row of events0 (2)",
                22,
                vec![row(
                    EVENTS0,
                    b"e",
                    Some(&balance_before),
                    Some(&balance_after),
                )],
            ),
            (
                "refused when applied: service (1), then events0 (2), then events1 (3)",
                23,
                vec![
                    row(SERVICE, b"k", None, Some(b"v")),
                    row(EVENTS0, b"e", None, Some(b"event")),
                    row(EVENTS0 + 1, b"x", None, Some(b"y")),
                ],
            ),
        ];
        out.push_str("  \"refusedWhenApplied\": [\n");
        for (i, (name, block, rows)) in refused.iter().enumerate() {
            let mut writer = Writer::new(*block, *block);
            for (database, key, before, after) in rows {
                writer.change(
                    *database,
                    &Change {
                        key,
                        before: before.as_deref(),
                        after: after.as_deref(),
                    },
                );
            }
            let bytes = writer.finish();
            let reference = reference(&bytes);
            out.push_str("    {\n");
            out.push_str(&format!("      \"name\": \"{name}\",\n"));
            out.push_str(&format!("      \"block\": {block},\n"));
            out.push_str("      \"changes\": [");
            for (j, (database, key, before, after)) in rows.iter().enumerate() {
                out.push_str(if j == 0 { "\n" } else { ",\n" });
                out.push_str(&format!(
                    "        {{\"database\": {database}, \"key\": \"{}\", \"before\": {}, \"after\": {}}}",
                    hex(key),
                    opt(before),
                    opt(after)
                ));
            }
            out.push_str("\n      ],\n");
            out.push_str(&format!("      \"delta\": \"{}\",\n", hex(&bytes)));
            out.push_str(&format!("      \"size\": {},\n", reference.size));
            out.push_str(&format!("      \"id\": \"{}\",\n", hex(&reference.id[..])));
            out.push_str("      \"applied\": \"refused\"\n");
            out.push_str(if i + 1 == refused.len() {
                "    }\n"
            } else {
                "    },\n"
            });
        }
        out.push_str("  ]\n}\n");
        out
    }
}
