//! Reconciliation between two devices of one account, over a verified
//! channel: making two sets of 16-byte ids equal (the message ids of a
//! conversation; the digests of the state entries).
//!
//! The simplest correct exchange. Each side sends a `Summary` (count and
//! xor) of each space. A side whose own summary differs from the one it
//! received sends its ids, newest first, at most `MAX_RECON_IDS`, as
//! `Have` frames. A side that has received a whole list sends a `Want`
//! for the ids it lacks; the other answers with the messages
//! (`Frame::Mail`, the sealed envelopes it kept) or the entries
//! (`Frame::State`). Both sides do this, so each ends with the union.
//! Nothing here trusts a list: what arrives goes through the receive
//! rules or the state merge like anything else.

use crate::wire::{Have, Space, Summary, Want, MAX_IDS_PER_FRAME, MAX_RECON_IDS};
use crate::Id;
use std::collections::BTreeSet;

/// The summary of a set of ids. They must be distinct; the order is nothing.
pub fn summary(space: Space, ids: &[Id]) -> Summary {
    let mut xor = [0u8; 16];
    for id in ids {
        for (x, b) in xor.iter_mut().zip(id) {
            *x ^= b;
        }
    }
    Summary {
        space,
        count: ids.len() as u32,
        xor,
    }
}

/// Whether the other side's summary is that of these ids: nothing to do.
pub fn matches(theirs: &Summary, mine: &[Id]) -> bool {
    *theirs == summary(theirs.space, mine)
}

/// This side's ids as frames: the first `MAX_RECON_IDS` of `newest_first`.
/// Always at least one frame (an empty set is an empty list).
pub fn have_frames(space: Space, newest_first: &[Id]) -> Vec<Have> {
    let ids = &newest_first[..newest_first.len().min(MAX_RECON_IDS)];
    let mut frames: Vec<Have> = ids
        .chunks(MAX_IDS_PER_FRAME)
        .map(|c| Have {
            space,
            more: true,
            ids: c.to_vec(),
        })
        .collect();
    if frames.is_empty() {
        frames.push(Have {
            space,
            more: true,
            ids: Vec::new(),
        });
    }
    frames.last_mut().expect("at least one frame").more = false;
    frames
}

/// The ids to ask for, as frames.
pub fn want_frames(space: Space, ids: &[Id]) -> Vec<Want> {
    ids.chunks(MAX_IDS_PER_FRAME)
        .map(|c| Want {
            space,
            ids: c.to_vec(),
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconError {
    /// More ids than a list may have, or a frame over its bound. The list is dropped.
    TooMany,
}

/// Gathers the `Have` frames of one peer into whole lists, one space at a time.
#[derive(Debug, Clone, Default)]
pub struct Collector {
    space: Option<Space>,
    ids: Vec<Id>,
}

impl Collector {
    pub fn new() -> Collector {
        Collector::default()
    }

    /// Takes one frame. Returns the space and its whole list with the last
    /// frame. A frame of another space than the list in progress starts anew.
    pub fn push(&mut self, have: Have) -> Result<Option<(Space, Vec<Id>)>, ReconError> {
        if self.space != Some(have.space) {
            self.space = Some(have.space);
            self.ids.clear();
        }
        if have.ids.len() > MAX_IDS_PER_FRAME || self.ids.len() + have.ids.len() > MAX_RECON_IDS {
            self.space = None;
            self.ids.clear();
            return Err(ReconError::TooMany);
        }
        self.ids.extend_from_slice(&have.ids);
        if have.more {
            return Ok(None);
        }
        self.space = None;
        Ok(Some((have.space, std::mem::take(&mut self.ids))))
    }
}

/// What a whole list of the other side means for this one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diff {
    /// They hold, this side lacks: ask with `Want`.
    pub want: Vec<Id>,
    /// This side holds (among its `MAX_RECON_IDS` newest), they did not
    /// list: send without being asked.
    pub push: Vec<Id>,
}

/// Compares this side's ids (`mine_newest_first`) with a whole list received.
pub fn diff(mine_newest_first: &[Id], theirs: &[Id]) -> Diff {
    let mine: BTreeSet<&Id> = mine_newest_first.iter().collect();
    let their: BTreeSet<&Id> = theirs.iter().collect();
    let window = &mine_newest_first[..mine_newest_first.len().min(MAX_RECON_IDS)];
    Diff {
        want: theirs
            .iter()
            .filter(|id| !mine.contains(id))
            .copied()
            .collect(),
        push: window
            .iter()
            .filter(|id| !their.contains(id))
            .copied()
            .collect(),
    }
}
