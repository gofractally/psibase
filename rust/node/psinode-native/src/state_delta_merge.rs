//! Merging state deltas (`doc/consensus/state-deltas.md`, section 10;
//! the design is `doc/src/psibase/state-deltas.md`, "The merge").
//!
//! The deltas of adjoining ranges, oldest first, give the delta of the
//! whole range. The bytes of the result are a function of the bytes of
//! the inputs, the same in any grouping. This module is the bytes and
//! nothing else: no file, no thread, no schedule (`state_delta_set.rs`).
//!
//! The vectors both nodes read are
//! `doc/consensus/vectors/state-delta-merge.json`.
//!
//! Not as the design has it: an input is in memory whole (a slice; the
//! caller may map a file), and a value with parts over it is held whole
//! while it is joined. The output is given out as it is made
//! ([`Merge::step`]).

use crate::state_delta::{
    is_defined, put_part_runs, put_varuint, read_runs, Input, Malformed, MAGIC, NOT_COVERED,
    NO_ROW, TAG_DATABASE, TAG_END, TAG_PART, TAG_PUT, TAG_REMOVE, VERSION,
};

/// Why a merge is refused. A refused merge has no output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(pub String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "state delta merge refused: {}", self.0)
    }
}
impl std::error::Error for Refused {}

fn refuse<T>(why: impl Into<String>) -> Result<T, Refused> {
    Err(Refused(why.into()))
}

/// One record under a cursor: where its parts are in its input.
#[derive(Debug, Clone, Copy)]
struct Rec {
    tag: u8,
    database: u32,
    /// The record's bytes, from its tag.
    start: usize,
    end: usize,
    key: (usize, usize),
    /// The value's length (put, part).
    len: usize,
    /// The value (put) or the runs (part).
    body: (usize, usize),
}

#[derive(Default)]
struct Cursor {
    at: usize,
    database: Option<u32>,
    last_key: Option<(usize, usize)>,
    /// A database record was read and no row of it yet.
    no_row: bool,
    current: Option<Rec>,
}

fn advance(bytes: &[u8], cursor: &mut Cursor, index: usize) -> Result<(), Refused> {
    let bad = |e: Malformed| Refused(format!("input {index} is not a state delta: {}", e.0));
    let mut input = Input {
        bytes,
        at: cursor.at,
    };
    cursor.current = None;
    loop {
        let start = input.at;
        let tag = input.byte().map_err(bad)?;
        match tag {
            TAG_END => {
                if cursor.no_row {
                    return Err(bad(Malformed(NO_ROW)));
                }
                if input.at != bytes.len() {
                    return Err(bad(Malformed("bytes after the end")));
                }
                cursor.at = start;
                return Ok(());
            }
            TAG_DATABASE => {
                let database = input.u32().map_err(bad)?;
                if cursor.no_row {
                    return Err(bad(Malformed(NO_ROW)));
                }
                if !is_defined(database) {
                    return Err(bad(Malformed(NOT_COVERED)));
                }
                if cursor.database.is_some_and(|d| d >= database) {
                    return Err(bad(Malformed("the databases are not in ascending order")));
                }
                cursor.no_row = true;
                cursor.database = Some(database);
                cursor.last_key = None;
            }
            TAG_PUT | TAG_REMOVE | TAG_PART => {
                let Some(database) = cursor.database else {
                    return Err(bad(Malformed("a row before any database")));
                };
                let key_len = input.length().map_err(bad)?;
                let key_at = input.at;
                let key = input.take(key_len).map_err(bad)?;
                if cursor.last_key.is_some_and(|(a, b)| &bytes[a..b] >= key) {
                    return Err(bad(Malformed(
                        "the rows of a database are not in ascending order of their keys",
                    )));
                }
                let (mut len, mut body) = (0, (input.at, input.at));
                if tag != TAG_REMOVE {
                    len = input.length().map_err(bad)?;
                    let from = input.at;
                    if tag == TAG_PUT {
                        input.take(len).map_err(bad)?;
                    } else {
                        read_runs(&mut input, len, |_, _| {}).map_err(bad)?;
                    }
                    body = (from, input.at);
                }
                cursor.last_key = Some((key_at, key_at + key_len));
                cursor.no_row = false;
                cursor.current = Some(Rec {
                    tag,
                    database,
                    start,
                    end: input.at,
                    key: (key_at, key_at + key_len),
                    len,
                    body,
                });
                cursor.at = input.at;
                return Ok(());
            }
            _ => return Err(bad(Malformed("a record of a kind this node does not read"))),
        }
    }
}

/// The header of a delta: its range, and where its records begin.
pub fn range_of(bytes: &[u8]) -> Result<(u32, u32), Malformed> {
    let mut input = Input { bytes, at: 0 };
    if input.take(4)? != MAGIC {
        return Err(Malformed("not a state delta"));
    }
    if input.byte()? != VERSION {
        return Err(Malformed("a version this node does not read"));
    }
    let first = input.u32()?;
    let last = input.u32()?;
    if first > last {
        return Err(Malformed("the range ends before it begins"));
    }
    Ok((first, last))
}

const HEADER: usize = 13;

/// A merge under way. The inputs are whole in memory (or mapped); the
/// output is appended to the caller's buffer a step at a time, so a long
/// merge can give way to another.
pub struct Merge<B: AsRef<[u8]>> {
    inputs: Vec<B>,
    cursors: Vec<Cursor>,
    to_base: bool,
    pub first_block: u32,
    pub last_block: u32,
    database: Option<u32>,
    begun: bool,
    done: bool,
    /// Records written, by kind: put, remove, part.
    pub counts: [u64; 3],
    /// The bytes of the inputs behind the cursors (for a measure of how far
    /// the merge is).
    scratch: Vec<u8>,
}

impl<B: AsRef<[u8]>> Merge<B> {
    /// `inputs`: two or more deltas, oldest first, each beginning at the
    /// block after the last block of the one before. `to_base`: the
    /// output is the base (removes are left out, every part must meet a
    /// put); then one input is allowed too.
    pub fn new(inputs: Vec<B>, to_base: bool) -> Result<Merge<B>, Refused> {
        if inputs.len() < 2 && !(to_base && inputs.len() == 1) {
            return refuse(if to_base {
                "the base is merged from one delta or more"
            } else {
                "a merge has two inputs or more"
            });
        }
        let mut ranges = Vec::new();
        for (i, input) in inputs.iter().enumerate() {
            let range = range_of(input.as_ref())
                .map_err(|e| Refused(format!("input {i} is not a state delta: {}", e.0)))?;
            if let Some((_, last)) = ranges.last().copied() {
                if last == u32::MAX || range.0 != last + 1 {
                    return refuse(format!(
                        "input {i} begins at block {} and the input before it ends at block {last}",
                        range.0
                    ));
                }
            }
            ranges.push(range);
        }
        let mut cursors = Vec::new();
        for (i, input) in inputs.iter().enumerate() {
            let mut cursor = Cursor {
                at: HEADER,
                ..Default::default()
            };
            advance(input.as_ref(), &mut cursor, i)?;
            cursors.push(cursor);
        }
        Ok(Merge {
            first_block: ranges[0].0,
            last_block: ranges[ranges.len() - 1].1,
            inputs,
            cursors,
            to_base,
            database: None,
            begun: false,
            done: false,
            counts: [0; 3],
            scratch: Vec::new(),
        })
    }

    fn row(&mut self, out: &mut Vec<u8>, database: u32) {
        if self.database != Some(database) {
            out.push(TAG_DATABASE);
            out.extend_from_slice(&database.to_le_bytes());
            self.database = Some(database);
        }
    }

    /// Appends output to `out` until at least `at_least` bytes were
    /// appended or the merge is done. `true`: done, the end is written.
    /// An error: the merge is refused, and what was given out is to be
    /// thrown away.
    pub fn step(&mut self, out: &mut Vec<u8>, at_least: usize) -> Result<bool, Refused> {
        if self.done {
            return Ok(true);
        }
        let from = out.len();
        if !self.begun {
            out.extend_from_slice(&MAGIC);
            out.push(VERSION);
            out.extend_from_slice(&self.first_block.to_le_bytes());
            out.extend_from_slice(&self.last_block.to_le_bytes());
            self.begun = true;
        }
        let mut having: Vec<usize> = Vec::with_capacity(self.inputs.len());
        while out.len() - from < at_least {
            // The lowest database and key under any cursor, and every
            // input that has it.
            having.clear();
            let mut lowest: Option<(u32, &[u8])> = None;
            for (i, cursor) in self.cursors.iter().enumerate() {
                let Some(rec) = &cursor.current else { continue };
                let at = (rec.database, &self.inputs[i].as_ref()[rec.key.0..rec.key.1]);
                match lowest.map(|low| at.cmp(&low)) {
                    Some(std::cmp::Ordering::Greater) => {}
                    Some(std::cmp::Ordering::Equal) => having.push(i),
                    _ => {
                        lowest = Some(at);
                        having.clear();
                        having.push(i);
                    }
                }
            }
            if having.is_empty() {
                out.push(TAG_END);
                self.done = true;
                return Ok(true);
            }
            // (ascending: the newest is the last)
            let newest_index = *having.last().expect("not empty");
            let newest = self.cursors[newest_index].current.expect("it has the key");
            let database = newest.database;
            match newest.tag {
                TAG_PUT => {
                    self.row(out, database);
                    out.extend_from_slice(
                        &self.inputs[newest_index].as_ref()[newest.start..newest.end],
                    );
                    self.counts[0] += 1;
                }
                TAG_REMOVE => {
                    if !self.to_base {
                        self.row(out, database);
                        out.extend_from_slice(
                            &self.inputs[newest_index].as_ref()[newest.start..newest.end],
                        );
                        self.counts[1] += 1;
                    }
                }
                _ if having.len() == 1 => {
                    if self.to_base {
                        return refuse("a part record with no put beneath it, into the base");
                    }
                    self.row(out, database);
                    out.extend_from_slice(
                        &self.inputs[newest_index].as_ref()[newest.start..newest.end],
                    );
                    self.counts[2] += 1;
                }
                _ => {
                    // Parts, newest first, until a put, a remove, or no
                    // older input.
                    let len = newest.len;
                    let mut kept = std::mem::take(&mut self.scratch);
                    kept.clear();
                    kept.resize(len, 0);
                    let mut beneath: Option<(usize, Rec)> = None;
                    for &i in having.iter().rev() {
                        let rec = self.cursors[i].current.expect("it has the key");
                        match rec.tag {
                            TAG_PART => {
                                if rec.len != len {
                                    return refuse(
                                        "part records of one row with different value lengths",
                                    );
                                }
                                let bytes = self.inputs[i].as_ref();
                                let mut input = Input {
                                    bytes: &bytes[..rec.body.1],
                                    at: rec.body.0,
                                };
                                read_runs(&mut input, len, |at, literal| {
                                    for (to, from) in
                                        kept[at..at + literal.len()].iter_mut().zip(literal)
                                    {
                                        *to ^= from;
                                    }
                                })
                                .expect("read once already");
                            }
                            TAG_PUT => {
                                if rec.len != len {
                                    return refuse(
                                        "a part record over a put of another value length",
                                    );
                                }
                                beneath = Some((i, rec));
                                break;
                            }
                            _ => return refuse("a part record over a remove"),
                        }
                    }
                    let key = &self.inputs[newest_index].as_ref()[newest.key.0..newest.key.1];
                    match beneath {
                        Some((i, put)) => {
                            let value = &self.inputs[i].as_ref()[put.body.0..put.body.1];
                            for (to, from) in kept.iter_mut().zip(value) {
                                *to ^= from;
                            }
                            if self.database != Some(database) {
                                out.push(TAG_DATABASE);
                                out.extend_from_slice(&database.to_le_bytes());
                                self.database = Some(database);
                            }
                            out.push(TAG_PUT);
                            put_varuint(out, key.len() as u64);
                            out.extend_from_slice(key);
                            put_varuint(out, len as u64);
                            out.extend_from_slice(&kept);
                            self.counts[0] += 1;
                        }
                        None => {
                            if self.to_base {
                                return refuse(
                                    "a part record with no put beneath it, into the base",
                                );
                            }
                            if self.database != Some(database) {
                                out.push(TAG_DATABASE);
                                out.extend_from_slice(&database.to_le_bytes());
                                self.database = Some(database);
                            }
                            out.push(TAG_PART);
                            put_varuint(out, key.len() as u64);
                            out.extend_from_slice(key);
                            put_varuint(out, len as u64);
                            put_part_runs(out, |i| kept[i], len);
                            self.counts[2] += 1;
                        }
                    }
                    self.scratch = kept;
                }
            }
            for &i in &having {
                advance(self.inputs[i].as_ref(), &mut self.cursors[i], i)?;
            }
        }
        Ok(false)
    }

    /// The bytes of the inputs, and how many of them are behind the
    /// cursors.
    pub fn progress(&self) -> (u64, u64) {
        let total = self.inputs.iter().map(|i| i.as_ref().len() as u64).sum();
        let read = self.cursors.iter().map(|c| c.at as u64).sum();
        (read, total)
    }
}

/// The merge of `inputs`, oldest first, whole: the canonical bytes of the
/// delta of their ranges together.
pub fn merge(inputs: &[&[u8]], to_base: bool) -> Result<Vec<u8>, Refused> {
    let mut merge = Merge::new(inputs.to_vec(), to_base)?;
    let mut out = Vec::new();
    while !merge.step(&mut out, usize::MAX)? {}
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state_delta::{reference, Reader, Record, Writer};

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }
    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len() / 2)
            .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    /// A record of a test's input.
    #[derive(Clone)]
    enum R {
        Put(&'static [u8]),
        Remove,
        /// The exclusive-or, written by the run rule.
        Part(&'static [u8]),
        /// A value length and runs as they are.
        Runs(usize, &'static [u8]),
    }

    fn delta(first: u32, last: u32, rows: &[(u32, &[u8], R)]) -> Vec<u8> {
        let mut writer = Writer::new(first, last);
        for (database, key, record) in rows {
            match record {
                R::Put(value) => writer.put(*database, key, value),
                R::Remove => writer.remove(*database, key),
                R::Part(xor) => writer.part(*database, key, xor),
                R::Runs(len, runs) => writer.part_with_runs(*database, key, *len, runs),
            }
        }
        writer.finish()
    }

    /// One row `k` of `service` (database 1), a block a record, from block 10.
    fn of_k(records: &[R]) -> Vec<Vec<u8>> {
        records
            .iter()
            .enumerate()
            .map(|(i, r)| delta(10 + i as u32, 10 + i as u32, &[(1, b"k", r.clone())]))
            .collect()
    }

    type Case = (&'static str, bool, Vec<Vec<u8>>);

    fn cases() -> Vec<Case> {
        use R::*;
        let mut cases: Vec<Case> = vec![
            ("hidden: put, part, remove, put", false, of_k(&[Put(&[0xaa, 0xaa]), Part(&[0, 1]), Remove, Put(&[0xbb])])),
            ("applied: put, part, part", false, of_k(&[Put(&[1, 2, 3, 4]), Part(&[0, 0, 0xff, 0]), Part(&[0x0f, 0, 0, 0])])),
            ("joined: part, part", false, of_k(&[Part(&[0, 0, 0xff, 0]), Part(&[0x0f, 0, 0, 0])])),
            ("cancelled: part, the same part", false, of_k(&[Part(&[0, 0, 0xff, 0]), Part(&[0, 0, 0xff, 0])])),
            ("cancelled: parts of a value of no bytes", false, of_k(&[Part(&[]), Part(&[])])),
            ("into the base: put, remove", true, of_k(&[Put(&[0xaa, 0xaa]), Remove])),
            ("refused: remove, part", false, of_k(&[Remove, Part(&[0, 0, 0xff, 0])])),
            ("refused: put, remove, part", false, of_k(&[Put(&[1, 2, 3, 4]), Remove, Part(&[0, 0, 0xff, 0])])),
            ("refused: put of four bytes, part of three", false, of_k(&[Put(&[1, 2, 3, 4]), Part(&[0, 0, 0xff])])),
            ("refused: part of four bytes, part of three", false, of_k(&[Part(&[0, 0, 0xff, 0]), Part(&[0, 0, 0xff])])),
            ("hidden: a part of another length under a put is passed over", false, of_k(&[Part(&[0, 0, 0xff]), Put(&[1, 2, 3, 4]), Part(&[1, 0, 0, 0])])),
            ("hidden: part, remove", false, of_k(&[Part(&[0, 0, 0xff, 0]), Remove])),
            ("remove, put", false, of_k(&[Remove, Put(&[7])])),
            ("put, put of the same value", false, of_k(&[Put(&[7]), Put(&[7])])),
            ("joined: the runs are written again (a gap of two is literal)", false, of_k(&[Part(&[1, 0, 0, 0, 0, 0, 0, 0]), Part(&[0, 0, 0, 2, 0, 0, 0, 0])])),
            ("joined: the runs are written again (a gap of three ends the run)", false, of_k(&[Part(&[1, 0, 0, 0, 0, 0, 0, 0]), Part(&[0, 0, 0, 0, 2, 0, 0, 0])])),
            ("joined: three parts, one byte cancels", false, of_k(&[Part(&[1, 0, 0, 0, 0, 9]), Part(&[1, 0, 0, 0, 0, 0]), Part(&[0, 0, 4, 0, 0, 0])])),
            ("joined: a part longer than its put would be stays a part", false, of_k(&[Part(&[1, 0, 0, 0]), Part(&[0, 2, 3, 4])])),
            ("applied: put, parts that cancel", false, of_k(&[Put(&[1, 2, 3, 4]), Part(&[0, 0, 0xff, 0]), Part(&[0, 0, 0xff, 0])])),
            ("into the base: put, part", true, of_k(&[Put(&[1, 2, 3, 4]), Part(&[0, 0, 0xff, 0])])),
            ("into the base: remove, put", true, of_k(&[Remove, Put(&[7])])),
            ("into the base, refused: part, part (no put beneath)", true, of_k(&[Part(&[0, 0, 0xff, 0]), Part(&[0x0f, 0, 0, 0])])),
            ("into the base, refused: remove, part", true, of_k(&[Remove, Part(&[0, 0, 0xff, 0])])),
            ("into the base: one input, a remove left out", true, vec![delta(2, 15, &[(0, b"n", Put(b"y")), (1, b"a", Put(b"x")), (1, b"k", Remove)])]),
            ("into the base: one input with no row", true, vec![delta(2, 15, &[])]),
            ("into the base, refused: one input with a part", true, vec![delta(2, 15, &[(1, b"a", Put(b"x")), (1, b"k", Part(&[0, 0, 0xff, 0]))])]),
            (
                "into the base: a database whose rows are all removed has no database record",
                true,
                vec![delta(2, 15, &[(0, b"n", Put(b"y")), (1, b"k", Put(b"x"))]), delta(16, 31, &[(1, b"k", Remove)])],
            ),
            (
                "into the base, refused: a part of a row the base does not hold",
                true,
                vec![delta(2, 15, &[(0, b"a", Put(b"x"))]), delta(16, 31, &[(0, b"k", Part(&[0, 0, 0xff, 0]))])],
            ),
            ("refused: one input", false, vec![delta(10, 10, &[(0, b"k", Put(b"x"))])]),
            ("refused: no input", false, vec![]),
            ("into the base, refused: no input", true, vec![]),
            ("refused: a block between the inputs", false, vec![delta(10, 11, &[]), delta(13, 13, &[])]),
            ("refused: the inputs overlap", false, vec![delta(10, 11, &[]), delta(11, 12, &[])]),
            ("refused: newest first", false, vec![delta(11, 11, &[]), delta(10, 10, &[])]),
            ("two inputs with no row", false, vec![delta(10, 11, &[]), delta(12, 15, &[])]),
            (
                "a key in one input is copied as it is: a part whose runs the run rule would not write",
                false,
                vec![delta(10, 10, &[(0, b"k", Runs(4, &[0, 4, 1, 0, 0, 0]))]), delta(11, 11, &[(0, b"l", Put(b"x"))])],
            ),
            (
                "a key in two inputs: such runs are written again",
                false,
                vec![delta(10, 10, &[(0, b"k", Runs(4, &[0, 4, 1, 0, 0, 0]))]), delta(11, 11, &[(0, b"k", Part(&[0, 0, 0, 0]))])],
            ),
            (
                "refused: the keys of an input are out of order",
                false,
                vec![unhex("5053534401 0a000000 0a000000 01 00000000 02 01 62 00 02 01 61 00 00".replace(' ', "").as_str()), delta(11, 11, &[])],
            ),
            (
                "refused: an input with a database record and no row after it (at the end)",
                false,
                vec![unhex("5053534401 0a000000 0a000000 01 00000000 00".replace(' ', "").as_str()), delta(11, 11, &[])],
            ),
            (
                "refused: an input with a database record and no row after it (before another database)",
                false,
                vec![delta(10, 10, &[]), unhex("5053534401 0b000000 0b000000 01 00000000 01 02000000 02 01 61 00 00".replace(' ', "").as_str())],
            ),
            (
                "refused: an input with a database number that is not defined (6)",
                false,
                vec![unhex("5053534401 0a000000 0a000000 01 06000000 02 01 61 00 00".replace(' ', "").as_str()), delta(11, 11, &[])],
            ),
            (
                "refused: an input with a database number that is not defined (16), after one that is",
                false,
                vec![unhex("5053534401 0a000000 0a000000 01 05000000 02 01 61 00 01 10000000 02 01 61 00 00".replace(' ', "").as_str()), delta(11, 11, &[])],
            ),
            (
                "refused: an input that ends inside a record",
                false,
                vec![unhex("5053534401 0a000000 0a000000 01 00000000 02 01 61 05 00".replace(' ', "").as_str()), delta(11, 11, &[])],
            ),
            (
                "refused: an input with bytes after the end",
                false,
                vec![delta(10, 10, &[]), unhex("5053534401 0b000000 0b000000 00 00".replace(' ', "").as_str())],
            ),
            (
                "refused: an input of another version",
                false,
                vec![unhex("5053534402 0a000000 0a000000 00".replace(' ', "").as_str()), delta(11, 11, &[])],
            ),
        ];
        cases.push((
            "three inputs, native (0) before service (1): keys in one, two and three of them",
            false,
            vec![
                delta(
                    16,
                    31,
                    &[
                        (0, &[0x01], Put(b"native")),
                        (1, b"", Put(b"empty key")),
                        (1, b"a", Put(&[1, 2, 3, 4, 5, 6, 7, 8])),
                        (1, b"b", Remove),
                        (1, b"d", Part(&[0, 0, 0, 0, 1, 0, 0, 0])),
                    ],
                ),
                delta(
                    32,
                    47,
                    &[
                        (0, &[0x01], Remove),
                        (0, &[0x01, 0x00], Put(b"")),
                        (1, b"a", Part(&[0xf0, 0, 0, 0, 0, 0, 0, 0])),
                        (1, b"b", Put(b"again")),
                        (1, b"c", Put(b"only here")),
                    ],
                ),
                delta(
                    48,
                    63,
                    &[
                        (0, &[0x02], Part(&[0, 0, 9])),
                        (1, b"a", Part(&[0, 0, 0, 0, 0, 0, 0, 0x0f])),
                        (1, b"d", Part(&[0, 0, 0, 0, 0, 0, 0, 2])),
                        (1, &[0xff], Remove),
                    ],
                ),
            ],
        ));
        cases.push((
            "events databases: events0 (2) and events3 (5) are merged as any database",
            false,
            vec![
                delta(
                    16,
                    31,
                    &[
                        (1, b"k", Put(b"service")),
                        (2, b"e", Put(&[1, 2, 3, 4])),
                        (5, b"z", Put(b"old")),
                    ],
                ),
                delta(
                    32,
                    47,
                    &[
                        (0, b"n", Put(b"native")),
                        (2, b"e", Part(&[0, 0, 0xff, 0])),
                        (5, b"y", Remove),
                        (5, b"z", Put(b"new")),
                    ],
                ),
            ],
        ));
        cases.push((
            "events databases, into the base: every database from 0 to 5, removes left out",
            true,
            vec![
                delta(
                    2,
                    15,
                    &[
                        (0, b"n", Put(b"0")),
                        (1, b"k", Put(b"1")),
                        (2, b"e", Put(&[1, 2, 3, 4])),
                        (3, b"e", Put(b"3")),
                        (4, b"e", Put(b"4")),
                        (5, b"z", Put(b"5")),
                    ],
                ),
                delta(
                    16,
                    31,
                    &[
                        (2, b"e", Part(&[0, 0, 0xff, 0])),
                        (3, b"e", Remove),
                        (5, b"y", Remove),
                    ],
                ),
            ],
        ));
        cases.push((
            "refused: an input whose databases are service (1) and then native (0)",
            false,
            vec![unhex("5053534401 0a000000 0a000000 01 01000000 02 01 61 00 01 00000000 02 01 61 00 00".replace(' ', "").as_str()), delta(11, 11, &[])],
        ));
        cases
    }

    fn make_vectors() -> String {
        let mut out = String::new();
        out.push_str("{\n");
        out.push_str("  \"definition\": \"doc/consensus/state-deltas.md, section 10\",\n");
        out.push_str("  \"note\": \"bytes are lower-case hex; a database number is 0 native, 1 service, 2 to 5 events0 to events3, 6 the merkle rows; inputs are deltas (doc/consensus/vectors/state-deltas.json), oldest first; toBase: the output is the base; a refused merge has output, size and id null; reason is the Rust node's text and is not part of the rule\",\n");
        out.push_str("  \"vectors\": [\n");
        let cases = cases();
        for (i, (name, to_base, inputs)) in cases.iter().enumerate() {
            let slices: Vec<&[u8]> = inputs.iter().map(Vec::as_slice).collect();
            let merged = merge(&slices, *to_base);
            out.push_str("    {\n");
            out.push_str(&format!("      \"name\": \"{name}\",\n"));
            out.push_str(&format!("      \"toBase\": {to_base},\n"));
            out.push_str("      \"inputs\": [");
            for (j, input) in inputs.iter().enumerate() {
                out.push_str(if j == 0 { "\n" } else { ",\n" });
                out.push_str(&format!("        \"{}\"", hex(input)));
            }
            out.push_str(if inputs.is_empty() {
                "],\n"
            } else {
                "\n      ],\n"
            });
            match merged {
                Ok(bytes) => {
                    let reference = reference(&bytes);
                    out.push_str("      \"refused\": false,\n");
                    out.push_str(&format!("      \"output\": \"{}\",\n", hex(&bytes)));
                    out.push_str(&format!("      \"size\": {},\n", reference.size));
                    out.push_str(&format!("      \"id\": \"{}\"\n", hex(&reference.id[..])));
                }
                Err(Refused(reason)) => {
                    out.push_str("      \"refused\": true,\n");
                    out.push_str(&format!("      \"reason\": \"{reason}\",\n"));
                    out.push_str(
                        "      \"output\": null,\n      \"size\": null,\n      \"id\": null\n",
                    );
                }
            }
            out.push_str(if i + 1 == cases.len() {
                "    }\n"
            } else {
                "    },\n"
            });
        }
        out.push_str("  ]\n}\n");
        out
    }

    /// `doc/consensus/vectors/state-delta-merge.json`.
    /// `PSIBASE_WRITE_STATE_DELTA_VECTORS=1` writes the file from the
    /// cases above.
    #[test]
    fn the_vectors() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../doc/consensus/vectors/state-delta-merge.json"
        );
        if std::env::var_os("PSIBASE_WRITE_STATE_DELTA_VECTORS").is_some() {
            std::fs::write(path, make_vectors()).unwrap();
        }
        let text =
            std::fs::read_to_string(path).expect("doc/consensus/vectors/state-delta-merge.json");
        assert_eq!(text, make_vectors(), "the file is what the cases make");
        let file: serde_json::Value = serde_json::from_str(&text).unwrap();
        let cases = file["vectors"].as_array().unwrap();
        let (mut refused, mut to_base) = (0, 0);
        for case in cases {
            let name = case["name"].as_str().unwrap();
            let inputs: Vec<Vec<u8>> = case["inputs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| unhex(i.as_str().unwrap()))
                .collect();
            let slices: Vec<&[u8]> = inputs.iter().map(Vec::as_slice).collect();
            let base = case["toBase"].as_bool().unwrap();
            to_base += base as u32;
            let merged = merge(&slices, base);
            if case["refused"].as_bool().unwrap() {
                assert!(merged.is_err(), "{name}");
                assert!(case["output"].is_null(), "{name}");
                refused += 1;
                continue;
            }
            let bytes = merged.unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(hex(&bytes), case["output"].as_str().unwrap(), "{name}");
            let reference = reference(&bytes);
            assert_eq!(reference.size, case["size"].as_u64().unwrap(), "{name}");
            assert_eq!(
                hex(&reference.id[..]),
                case["id"].as_str().unwrap(),
                "{name}"
            );
            // the output is a delta
            let mut reader = Reader::new(&bytes).unwrap();
            while let Some(record) = reader.next().unwrap() {
                assert!(
                    !(base && !matches!(record, Record::Put { .. })),
                    "{name}: the base holds puts only"
                );
            }
            // in steps of a byte it is the same
            let mut merge = Merge::new(slices.clone(), base).unwrap();
            let mut out = Vec::new();
            while !merge.step(&mut out, 1).unwrap() {}
            assert_eq!(out, bytes, "{name}");
        }
        assert!(
            refused >= 12 && to_base >= 8 && cases.len() >= 35,
            "{refused} {to_base} {}",
            cases.len()
        );
    }

    /// The worked examples of the design, by their bytes.
    #[test]
    fn the_worked_examples() {
        use R::*;
        let records = |inputs: &[R]| {
            let inputs = of_k(inputs);
            let slices: Vec<&[u8]> = inputs.iter().map(Vec::as_slice).collect();
            merge(&slices, false).map(|bytes| bytes[HEADER..].to_vec())
        };
        let k = |rest: &[u8]| Ok([&[1, 1, 0, 0, 0][..], rest, &[0]].concat());
        assert_eq!(
            records(&[Put(&[0xaa, 0xaa]), Part(&[0, 1]), Remove, Put(&[0xbb])]),
            k(&[2, 1, b'k', 1, 0xbb])
        );
        assert_eq!(
            records(&[
                Put(&[1, 2, 3, 4]),
                Part(&[0, 0, 0xff, 0]),
                Part(&[0x0f, 0, 0, 0])
            ]),
            k(&[2, 1, b'k', 4, 0x0e, 2, 0xfc, 4])
        );
        // 0f 00 ff 00: one literal run of three (a gap of one), one zero byte at the end
        assert_eq!(
            records(&[Part(&[0, 0, 0xff, 0]), Part(&[0x0f, 0, 0, 0])]),
            k(&[4, 1, b'k', 4, 0, 3, 0x0f, 0, 0xff, 1, 0])
        );
        // cancelled: the value length, then one run of four zero bytes and no literal
        assert_eq!(
            records(&[Part(&[0, 0, 0xff, 0]), Part(&[0, 0, 0xff, 0])]),
            k(&[4, 1, b'k', 4, 4, 0])
        );
        // a value of no bytes has no runs
        assert_eq!(records(&[Part(&[]), Part(&[])]), k(&[4, 1, b'k', 0]));
        assert!(records(&[Remove, Part(&[0, 0, 0xff, 0])]).is_err());
        let base = of_k(&[Put(&[0xaa, 0xaa]), Remove]);
        assert_eq!(merge(&[&base[0], &base[1]], true).unwrap()[HEADER..], [0]);
    }

    /// A small generator (the tests need no crate for it).
    struct Random(u64);
    impl Random {
        fn next(&mut self, below: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) % below
        }
    }

    /// Deltas of blocks made from a model of the state, merged in every
    /// grouping: the same bytes; and the merged delta applied to the
    /// state before gives the state after.
    #[test]
    fn grouping_does_not_matter_and_the_merge_is_the_range() {
        use crate::state_delta::{apply_part, Change};
        use std::collections::BTreeMap;
        type State = BTreeMap<(u32, Vec<u8>), Vec<u8>>;
        let apply = |state: &mut State, bytes: &[u8]| {
            let mut reader = Reader::new(bytes).unwrap();
            while let Some(record) = reader.next().unwrap() {
                match record {
                    Record::Put {
                        database,
                        key,
                        value,
                    } => {
                        state.insert((database, key.to_vec()), value.to_vec());
                    }
                    Record::Remove { database, key } => {
                        state.remove(&(database, key.to_vec()));
                    }
                    Record::Part {
                        database,
                        key,
                        len,
                        runs,
                    } => {
                        let row = state
                            .get_mut(&(database, key.to_vec()))
                            .expect("a part of a row that is there");
                        *row = apply_part(row, len, runs).unwrap();
                    }
                }
            }
        };
        for seed in 0..40u64 {
            let mut random = Random(seed * 7919 + 1);
            let mut state = State::new();
            let mut deltas: Vec<Vec<u8>> = Vec::new();
            let mut states: Vec<State> = vec![state.clone()];
            let blocks = 2 + random.next(7) as u32;
            for block in 0..blocks {
                let mut changes: BTreeMap<(u32, Vec<u8>), Option<Vec<u8>>> = BTreeMap::new();
                for _ in 0..random.next(12) {
                    let key = (random.next(3) as u32, vec![b'a' + random.next(6) as u8]);
                    let after = match (random.next(5), state.get(&key)) {
                        (0, _) => None,
                        (1 | 2, Some(before)) => {
                            let mut after = before.clone();
                            if !after.is_empty() {
                                let at = random.next(after.len() as u64) as usize;
                                after[at] ^= random.next(256) as u8;
                            }
                            Some(after)
                        }
                        _ => Some(
                            (0..random.next(40))
                                .map(|_| random.next(256) as u8)
                                .collect(),
                        ),
                    };
                    changes.insert(key, after);
                }
                let mut writer = Writer::new(100 + block, 100 + block);
                for ((database, key), after) in &changes {
                    let before = state.get(&(*database, key.clone()));
                    writer.change(
                        *database,
                        &Change {
                            key,
                            before: before.map(Vec::as_slice),
                            after: after.as_deref(),
                        },
                    );
                }
                let bytes = writer.finish();
                apply(&mut state, &bytes);
                deltas.push(bytes);
                states.push(state.clone());
            }
            let slices: Vec<&[u8]> = deltas.iter().map(Vec::as_slice).collect();
            let all = merge(&slices, false).unwrap();
            // the merged delta is the range's
            let mut from_first = states[0].clone();
            apply(&mut from_first, &all);
            assert_eq!(from_first, state, "seed {seed}");
            // every split in two, each side merged first (or as it is)
            let side = |part: &[&[u8]]| {
                if part.len() == 1 {
                    part[0].to_vec()
                } else {
                    merge(part, false).unwrap()
                }
            };
            for cut in 1..slices.len() {
                let (left, right) = (side(&slices[..cut]), side(&slices[cut..]));
                assert_eq!(
                    merge(&[&left, &right], false).unwrap(),
                    all,
                    "seed {seed} cut {cut}"
                );
            }
            // two at a time from the left
            let mut folded = deltas[0].clone();
            for next in &deltas[1..] {
                folded = merge(&[&folded, next], false).unwrap();
            }
            assert_eq!(folded, all, "seed {seed}");
            // into the base: the state itself, as puts (the first state is empty)
            let base = merge(&slices, true).unwrap();
            let mut writer = Writer::new(100, 100 + blocks - 1);
            for ((database, key), value) in &state {
                writer.put(*database, key, value);
            }
            assert_eq!(base, writer.finish(), "seed {seed}");
            // and the base of a part of the range with the rest merged in
            for cut in 1..slices.len() {
                let first = merge(&slices[..cut], true).unwrap();
                let rest = side(&slices[cut..]);
                assert_eq!(
                    merge(&[&first, &rest], true).unwrap(),
                    base,
                    "seed {seed} cut {cut}"
                );
            }
        }
    }
}
