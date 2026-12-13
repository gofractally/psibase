//! A packed `Sealed` larger than a frame (or an introduction larger than
//! a signalling event), as parts, and back.
//!
//! Bounded: a whole is at most `MAX_SEALED` bytes in at most `MAX_PARTS`
//! parts; an assembler holds a limited number of incomplete sets and
//! forgets the oldest for a new one (it has no clock: a caller that wants
//! a time limit drops the assembler's sets with `clear`).

use crate::keys::digest;
use crate::wire::{Part, MAX_PARTS, MAX_PART_BYTES, MAX_SEALED};
use crate::Id;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartError {
    /// Over `MAX_SEALED` bytes, or over `MAX_PARTS` parts of the given size.
    TooLarge,
    /// A count of zero or over the cap, an index outside it, an empty part
    /// or one over its bound, or a part that disagrees with its set.
    Malformed,
    /// The parts are all here and are not what their id names. The set is dropped.
    BadDigest,
}

/// The id of a whole: the first 16 bytes of its SHA-256.
pub fn part_id(whole: &[u8]) -> Id {
    let hash = digest(b"", whole);
    let mut id = [0u8; 16];
    id.copy_from_slice(&hash[..16]);
    id
}

/// Splits `whole` into parts of at most `chunk` bytes (`MAX_PART_BYTES`
/// for a frame, `SIGNAL_PART_BYTES` for a signalling event).
pub fn split(whole: &[u8], chunk: usize) -> Result<Vec<Part>, PartError> {
    if chunk == 0 || chunk > MAX_PART_BYTES || whole.is_empty() {
        return Err(PartError::Malformed);
    }
    if whole.len() > MAX_SEALED {
        return Err(PartError::TooLarge);
    }
    let count = (whole.len() + chunk - 1) / chunk;
    if count > MAX_PARTS {
        return Err(PartError::TooLarge);
    }
    let id = part_id(whole);
    Ok(whole
        .chunks(chunk)
        .enumerate()
        .map(|(index, bytes)| Part {
            id,
            index: index as u16,
            count: count as u16,
            bytes: bytes.to_vec(),
        })
        .collect())
}

#[derive(Debug, Clone)]
struct Pending {
    id: Id,
    chunks: Vec<Option<Vec<u8>>>,
    bytes: usize,
}

/// Collects the parts of one sender (one channel, or one account's signals).
#[derive(Debug, Clone)]
pub struct Assembler {
    max_pending: usize,
    /// Oldest first.
    pending: Vec<Pending>,
}

impl Assembler {
    /// `max_pending`: how many incomplete sets are kept (at least 1).
    pub fn new(max_pending: usize) -> Assembler {
        Assembler {
            max_pending: max_pending.max(1),
            pending: Vec::new(),
        }
    }

    /// Incomplete sets held.
    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    /// Bytes held in incomplete sets.
    pub fn held_bytes(&self) -> usize {
        self.pending.iter().map(|p| p.bytes).sum()
    }

    /// Drops every incomplete set.
    pub fn clear(&mut self) {
        self.pending.clear();
    }

    /// Takes one part, in any order. Returns the whole when it is the
    /// last one missing. A repeated part is ignored.
    pub fn push(&mut self, part: Part) -> Result<Option<Vec<u8>>, PartError> {
        let count = part.count as usize;
        if count == 0
            || count > MAX_PARTS
            || part.index as usize >= count
            || part.bytes.is_empty()
            || part.bytes.len() > MAX_PART_BYTES
        {
            return Err(PartError::Malformed);
        }
        let at = match self.pending.iter().position(|p| p.id == part.id) {
            Some(at) => at,
            None => {
                if self.pending.len() >= self.max_pending {
                    self.pending.remove(0);
                }
                self.pending.push(Pending {
                    id: part.id,
                    chunks: vec![None; count],
                    bytes: 0,
                });
                self.pending.len() - 1
            }
        };
        let set = &mut self.pending[at];
        if set.chunks.len() != count {
            return Err(PartError::Malformed);
        }
        let slot = &mut set.chunks[part.index as usize];
        if slot.is_some() {
            return Ok(None);
        }
        if set.bytes + part.bytes.len() > MAX_SEALED {
            self.pending.remove(at);
            return Err(PartError::TooLarge);
        }
        set.bytes += part.bytes.len();
        *slot = Some(part.bytes);
        if set.chunks.iter().any(|c| c.is_none()) {
            return Ok(None);
        }
        let set = self.pending.remove(at);
        let mut whole = Vec::with_capacity(set.bytes);
        for chunk in set.chunks.into_iter().flatten() {
            whole.extend_from_slice(&chunk);
        }
        if part_id(&whole) != set.id {
            return Err(PartError::BadDigest);
        }
        Ok(Some(whole))
    }
}
