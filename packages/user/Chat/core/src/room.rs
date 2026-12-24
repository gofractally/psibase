//! A PUBLIC ROOM, AS A DEVICE THAT RECEIVES JUDGES IT. A room's lines and
//! the notes on them are never on chain: they go from device to device,
//! clear and signed. What the chain keeps is the room's government (who is
//! a member, who was removed, who holds which right, the room's settings).
//! So every device decides for itself, by the same rule, what it shows and
//! passes on, and what it drops.
//!
//! The rule is here as pure functions. Everything they need is handed in:
//! the writer's key and its standing as the caller read them from the
//! chain, the receiver's time, whether the id was seen, the writer's rate.
//! Nothing here reads a chain, a clock or a store.
//!
//! - [`judge_line`] and [`judge_note`]: accept, or drop with a reason. What
//!   is dropped is not shown and NOT PASSED ON ([`Judged::passed_on`]), so
//!   what a removed writer sends ends at the first honest device. They are
//!   the one door: nothing else says that a line or a note is good.
//! - [`Pinned`]: of the pin notes a device believed, which one holds.
//! - [`missing`] and [`earlier`]: the messages that held lines name and the
//!   device does not hold, and what the page draws before the oldest
//!   message it shows.
//!
//! EARLIER MESSAGES ARE ASKED FOR, device to device: `RoomAsk` and
//! `RoomAnswer` (`crate::wire`). Neither is signed and neither is judged
//! here: what an answer brings is lines and notes, each judged as history
//! like any other, and what it says beyond them is one peer's word.
//!
//! LIVE AND HISTORY. A line that arrives as it is written ([`Arrival::Live`])
//! is held to the receiver's clock (`ROOM_LIVE_WINDOW_MS` either way) and to
//! the writer's rate. One that arrives later, from a device that kept it
//! ([`Arrival::History`]), is held to neither: it is old, and it comes as
//! fast as it is fetched. It is held to everything else, and to ONE side of
//! the clock: a line dated later than the receiver's time and the window is
//! dropped however it arrives. History is the past; a note dated next year
//! would otherwise be the newest for a year.
//!
//! THE STANDING IS THE CALLER'S. A line is judged by the standing handed
//! in. Whether that is the writer's standing now or at the line's time is
//! the caller's to decide and to read.
//!
//! THE ID IS COMPUTED. No line and no note carries an id: it is the first
//! 16 bytes of a digest of its author and of what its author signed
//! (`crate::clear::room_line_id`, `room_note_id`). `seen`, `reply_to`,
//! `after`, the line a note takes back or pins, and the pin that holds all
//! mean that id. A copy of a line that another member signs is another
//! line with another id, and shadows nothing.
//!
//! A LINE ENDS. A room may have a timer, and a line may ask for an end of
//! its own (`RoomLineSigned::expire`). [`line_end`] is the one place that
//! says when a line ends: the judge drops a line at or past its end, live
//! and as history, and whatever keeps a line or passes it on asks the same
//! function. A note has no end.
//!
//! A DELETE ACTS ON LINES ONLY. A line's id and a note's are made under
//! two labels, so the 32 bytes of a note show nobody to be the writer of
//! a line. A holder of the right to delete may name any id; a delete that
//! names a note's id changes nothing.

use crate::clear::{room_line_id_of, room_note_id, verify_room_line, verify_room_note, ClearError};
use crate::keys::PinnedKey;
use crate::wire::{
    RoomDelete, RoomLine, RoomLineSigned, RoomName, RoomNote, RoomNoteSigned, RoomNoteWhat,
    ROOM_LIVE_WINDOW_MS, ROOM_RATE_BURST, ROOM_RATE_EVERY_MS,
};
use crate::Id;
use std::collections::BTreeSet;

/// The right to take back anybody's message (a bit of [`Standing::rights`],
/// as the chain keeps an administrator's rights).
pub const RIGHT_DELETE: u32 = 2;
/// The right to say which message is the pinned one.
pub const RIGHT_PIN: u32 = 16;

/// A writer's standing in a room, as the caller read it from the chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Standing {
    pub member: bool,
    /// When it joined, in milliseconds.
    pub joined_ms: u64,
    /// Removed from the room: nothing of it is taken, whatever else is so.
    pub removed: bool,
    /// Its rights as an administrator of the room; 0: it is none. The
    /// room's owner is handed in with every right.
    pub rights: u32,
}

/// The room, and the settings of it a line is judged by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room<'a> {
    /// Its name: a line or a note that names another room is not of it.
    pub name: &'a RoomName,
    /// Only administrators write lines.
    pub admins_only: bool,
    /// How long after joining an account writes nothing, in milliseconds.
    pub wait_ms: u64,
    /// The room's timer in seconds; 0: off. As the caller read it for the
    /// line's time: which time's setting a line is judged by is the
    /// caller's, as the standing is.
    pub timer: u32,
}

/// How a line reached this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrival {
    /// As it was written.
    Live,
    /// Later, from a device that kept it.
    History,
}

/// A writer's rate in a room, kept by the receiver for each writer: the
/// time by which the writer has nothing on account. `ROOM_RATE_BURST` at
/// once, then one each `ROOM_RATE_EVERY_MS`. The default: it wrote nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rate {
    pub clear_at_ms: u64,
}

/// What a device knows when a line or a note of a room reaches it.
#[derive(Debug, Clone, Copy)]
pub struct Reception<'a> {
    pub room: Room<'a>,
    /// The writer's key row, read from the chain, at the version the line
    /// names.
    pub key: &'a PinnedKey,
    pub standing: Standing,
    pub arrival: Arrival,
    /// The receiver's time.
    pub now_ms: u64,
    /// Whether this device accepted a line or a note with this id before
    /// (its computed id: `crate::clear::room_line_id`, `room_note_id`).
    pub seen: bool,
    pub rate: Rate,
}

/// Why a line or a note was dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dropped {
    /// Its id was accepted before.
    Seen,
    /// Not its author's: malformed, another account's, another version of
    /// the key row than the one handed in, or the signature.
    Unsigned(ClearError),
    /// Signed for another room than the one it came in.
    OtherRoom,
    /// Its author was removed from the room.
    Removed,
    /// Its author is no member of the room.
    NotMember,
    /// Written sooner after its author joined than the room's wait.
    Waiting,
    /// Only administrators write here, and its author is none.
    AdminsOnly,
    /// A note whose author may not say what it says.
    NoRight,
    /// Dated later than the receiver's time and the window; or, live,
    /// earlier.
    OutOfTime,
    /// A line at or past its end ([`line_end`]).
    Ended,
    /// Live, and faster than its writer's rate.
    TooFast,
}

/// What became of a line or a note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Judged {
    /// Shown and passed on. The writer's rate after it: the caller keeps it
    /// for the writer's next.
    Accepted(Rate),
    Dropped(Dropped),
}

impl Judged {
    /// Whether the device hands it to its neighbours: what it accepted, and
    /// nothing it dropped.
    pub fn passed_on(&self) -> bool {
        matches!(self, Judged::Accepted(_))
    }
}

/// A line's end, in milliseconds: its own time, and then the smallest
/// non-zero of the room's timer and the line's own `expire`, which are
/// seconds. Neither is non-zero: the line does not end. A line that asks
/// for longer than the room allows is not refused: it lives the room's
/// time.
///
/// THE ONE PLACE THAT SAYS A LINE'S END. `timer`: the room's, as the
/// caller read it for the line's time. A line is over AT its end: at that
/// millisecond and after it.
pub fn line_end(line: &RoomLineSigned, timer: u32) -> Option<u64> {
    let life = match (timer, line.expire) {
        (0, 0) => return None,
        (0, own) => own,
        (rooms, 0) => rooms,
        (rooms, own) => rooms.min(own),
    };
    Some(line.at_ms.saturating_add(1000 * u64::from(life)))
}

/// What every line and every note is held to, whoever wrote it and whatever
/// it says. `end`: a line's end; a note has none. `right`: what is asked of
/// a note's author beyond that.
fn judged(
    at: &Reception,
    room: &RoomName,
    at_ms: u64,
    signed: impl FnOnce() -> Result<(), ClearError>,
    line: bool,
    end: Option<u64>,
    right: impl FnOnce() -> Result<(), Dropped>,
) -> Result<Rate, Dropped> {
    if at.seen {
        return Err(Dropped::Seen);
    }
    signed().map_err(Dropped::Unsigned)?;
    if room != at.room.name {
        return Err(Dropped::OtherRoom);
    }
    if at.standing.removed {
        return Err(Dropped::Removed);
    }
    if !at.standing.member {
        return Err(Dropped::NotMember);
    }
    // (By the line's own time, so that every device answers alike.)
    if at_ms < at.standing.joined_ms.saturating_add(at.room.wait_ms) {
        return Err(Dropped::Waiting);
    }
    if line && at.room.admins_only && at.standing.rights == 0 {
        return Err(Dropped::AdminsOnly);
    }
    right()?;
    let live = at.arrival == Arrival::Live;
    if at_ms > at.now_ms.saturating_add(ROOM_LIVE_WINDOW_MS)
        || (live && at_ms.saturating_add(ROOM_LIVE_WINDOW_MS) < at.now_ms)
    {
        return Err(Dropped::OutOfTime);
    }
    // (However it arrives; and before the rate: an ended line costs its
    // writer nothing.)
    if end.is_some_and(|end| at.now_ms >= end) {
        return Err(Dropped::Ended);
    }
    if !live {
        return Ok(at.rate);
    }
    // What a writer may have on account and still write: a burst less one.
    let credit = (ROOM_RATE_BURST - 1) * ROOM_RATE_EVERY_MS;
    if at.rate.clear_at_ms > at.now_ms.saturating_add(credit) {
        return Err(Dropped::TooFast);
    }
    Ok(Rate {
        clear_at_ms: at
            .rate
            .clear_at_ms
            .max(at.now_ms)
            .saturating_add(ROOM_RATE_EVERY_MS),
    })
}

fn said(judged: Result<Rate, Dropped>) -> Judged {
    match judged {
        Ok(rate) => Judged::Accepted(rate),
        Err(why) => Judged::Dropped(why),
    }
}

/// Judges a line of a public room that reached this device.
///
/// Accepted: its id was not seen; it is its author's, by the key handed in;
/// it is signed for this room; its author is a member, was not removed,
/// joined at least the room's wait before it wrote, and is an administrator
/// where only they write; it is not dated later than the receiver's time
/// and the window; live, it is not dated earlier; it is not at or past its
/// end ([`line_end`], by the room's timer handed in); and, live, it is
/// within its writer's rate.
pub fn judge_line(line: &RoomLine, at: &Reception) -> Judged {
    said(judged(
        at,
        &line.line.room,
        line.line.at_ms,
        || verify_room_line(line, at.key),
        true,
        line_end(&line.line, at.room.timer),
        || Ok(()),
    ))
}

/// Judges a note on a message of a public room that reached this device.
///
/// A note is held to all a line is held to but two things: where only
/// administrators write, a member still takes back a line of its own; and
/// a note has no end, whatever the room's timer. And
/// its author must have the right to say what it says. PINNED, or no
/// longer: by a holder of the right to pin. TAKEN BACK: by a holder of the
/// right to delete; or by the line's own author, who shows that it is so.
///
/// AN OWN DELETE SHOWS ITS AUTHOR, and the device needs to hold nothing of
/// the line: the note hands on what the line's signature was over
/// (`RoomDelete::signed`), and the id of the line that the NOTE'S author
/// signed as those 32 bytes is the id the note names. Another account's
/// 32 bytes give another id; so do those of another line. A device that
/// came after the line was taken back believes the note all the same, and
/// nothing waits for a line that no device has to give.
pub fn judge_note(note: &RoomNote, at: &Reception) -> Judged {
    let said_by = note.note.author;
    let rights = at.standing.rights;
    said(judged(
        at,
        &note.note.room,
        note.note.at_ms,
        || verify_room_note(note, at.key),
        false,
        None,
        || match &note.note.what {
            RoomNoteWhat::Delete(_) if rights & RIGHT_DELETE != 0 => Ok(()),
            RoomNoteWhat::Delete(RoomDelete {
                id,
                signed: Some(signed),
            }) if room_line_id_of(said_by, signed) == *id => Ok(()),
            RoomNoteWhat::Delete(_) => Err(Dropped::NoRight),
            RoomNoteWhat::Pin(_) if rights & RIGHT_PIN != 0 => Ok(()),
            RoomNoteWhat::Pin(_) => Err(Dropped::NoRight),
        },
    ))
}

/// The room's pin as a device holds it: what the NEWEST pin note it
/// believed says. The default: none was believed.
///
/// NEWEST is the later `at_ms`, and of two of one time the larger id of the
/// note: the time is inside what the note signs and the id is computed from
/// it, so every device that believed the same notes holds the same pin, in
/// whatever order they came.
///
/// WHY A FORGER CANNOT MOVE IT. Only a note that [`judge_note`] accepted is
/// handed here: one signed by an account that holds the right to pin by the
/// chain's own word. Its time and its id cannot be changed by anybody else
/// (the signature), an accepted note is not taken twice (its id), and a
/// note dated later than the receiver's time and the window is dropped
/// however it arrives, so not even a holder of the right dates one so far
/// ahead that no later pin is newer. An old pin sent again is older than
/// the one held, and changes nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pinned {
    /// The time and the id of the note that holds.
    pub at_ms: u64,
    pub note: Id,
    /// The pinned message; none: nothing is pinned.
    pub message: Option<Id>,
}

impl Pinned {
    /// Takes a note that was ACCEPTED. Whether it holds now: it says which
    /// message is pinned, or that none is, and it is newer than the one
    /// held.
    pub fn take(&mut self, note: &RoomNoteSigned) -> bool {
        let RoomNoteWhat::Pin(message) = note.what else {
            return false;
        };
        // (An accepted note has an id.)
        let Ok(id) = room_note_id(note) else {
            return false;
        };
        if (note.at_ms, id) <= (self.at_ms, self.note) {
            return false;
        }
        *self = Pinned {
            at_ms: note.at_ms,
            note: id,
            message,
        };
        true
    }
}

// ------------------------------------------------------- earlier messages

/// The messages that held lines NAME and this device does not hold: each
/// once, in the order of their ids. `held`: every line the device holds, as
/// its id (`crate::clear::room_line_id`) and the ids it names
/// (`RoomLineSigned::after`); a line the device knows was taken back is
/// handed in too, naming nothing.
pub fn missing<'a>(held: impl IntoIterator<Item = (&'a Id, &'a [Id])>) -> Vec<Id> {
    let mut have = BTreeSet::new();
    let mut named = BTreeSet::new();
    for (id, after) in held {
        have.insert(*id);
        named.extend(after.iter().copied());
    }
    named.difference(&have).copied().collect()
}

/// A request for the messages before the oldest held, and what came of it
/// so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asked {
    /// When it was made, by the clock `earlier` is asked with.
    pub at_ms: u64,
    /// How many peers were asked.
    pub peers: u32,
    /// Of them: how many gave messages,
    pub gave: u32,
    /// how many answered that they have none to give,
    pub empty: u32,
    /// and how many answered that nothing is earlier: the oldest message
    /// this device holds is the room's first.
    pub start: u32,
}

/// What a device knows of what lies before the oldest message it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Before {
    /// A held line names a message that is not held ([`missing`] is not
    /// empty).
    pub missing: bool,
    /// This device made the room.
    pub made_here: bool,
    /// The peers there are to ask.
    pub peers: u32,
    /// The last request, unless the caller forgot it: it does when what the
    /// device holds changes, or a peer comes that was not asked.
    pub asked: Option<Asked>,
    /// This device dropped messages of the room to stay within what it
    /// keeps, and takes nothing as old as them again.
    pub not_kept: bool,
}

/// What the page draws before the oldest message it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Earlier {
    /// There is more to ask for, or there may be: nothing was asked yet, or
    /// what was asked brought messages.
    More,
    /// A request is open.
    Arriving,
    /// None is to be had now: no peer asked gave any (each had none, or the
    /// wait ran out), or there is no peer to ask.
    None,
    /// The room starts here: a peer asked says nothing is earlier, or this
    /// device made the room. Never while a named message is missing.
    Start,
    /// This device keeps no more: it dropped what was here to stay within
    /// what it keeps, and no peer is asked for it.
    NotKept,
}

/// The state of what lies before the oldest held message. `now_ms` and
/// `wait_ms`: the caller's clock, and how long a request stays open with no
/// answer.
///
/// In this order. The device dropped what was here to stay within what it
/// keeps: NOT KEPT, whatever else is so (nothing as old is taken again, so
/// nothing is asked and nothing can arrive). The device made the room and
/// misses nothing a line names: START. Nothing was asked (a request to no peer is none): NONE
/// where there is no peer, else MORE. A request is open until every peer
/// asked answered or the wait passed since it was made: ARRIVING. It is
/// over: a peer gave messages, MORE (more may lie behind them); else a
/// peer said nothing is earlier and nothing named is missing, START; else
/// NONE.
///
/// A NAMED MESSAGE THAT IS MISSING never lets START be said, whoever says
/// that nothing is earlier: the line that names it is signed. Whether it
/// can be had is found by asking, so by itself it is MORE and after a
/// request that brought nothing NONE, as for any other.
///
/// NONE is not for ever: the caller forgets the request when what the
/// device holds changes or a peer comes that was not asked, and the state
/// is MORE again.
pub fn earlier(known: &Before, now_ms: u64, wait_ms: u64) -> Earlier {
    if known.not_kept {
        return Earlier::NotKept;
    }
    if known.made_here && !known.missing {
        return Earlier::Start;
    }
    let Some(asked) = known.asked.filter(|asked| asked.peers > 0) else {
        return if known.peers == 0 {
            Earlier::None
        } else {
            Earlier::More
        };
    };
    let answered = asked
        .gave
        .saturating_add(asked.empty)
        .saturating_add(asked.start);
    if answered < asked.peers && now_ms.saturating_sub(asked.at_ms) < wait_ms {
        return Earlier::Arriving;
    }
    if asked.gave > 0 {
        return Earlier::More;
    }
    if asked.start > 0 && !known.missing {
        return Earlier::Start;
    }
    Earlier::None
}
