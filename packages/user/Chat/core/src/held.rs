//! THE ROOM A DEVICE KEEPS: everything one device holds of ONE public room,
//! and the only way anything gets into it or out of it ([`HeldRoom`]).
//!
//! Pure, like the judge (`crate::room`), which it uses as it is: it reads
//! no chain, no clock and no store and draws no random bytes. The time,
//! the writer's key and standing and the room's settings are handed in
//! with each call ([`Writer`]), and every call that changes the value
//! answers WHAT TO WRITE ([`Writes`]): the caller keeps the rows, and the
//! value is made again from them ([`HeldRoom::from_rows`]).
//!
//! TAKING IN ([`HeldRoom::take_line`], [`HeldRoom::take_note`]). The value
//! computes the id, knows whether it was seen, and asks the judge. What
//! the judge dropped is dropped. What it accepted is kept, unless the
//! holder has a reason of its own ([`Why`]). PASSED ON is only what
//! arrived live, was accepted, and was kept or changed something: nothing
//! dropped, nothing that arrived as history, and no note that says
//! nothing new. A writer's rate is charged for what is passed on and for
//! nothing else.
//!
//! WHAT IS KEPT. SLOTS, in one order, by ([`RoomKey`]) the line's time and
//! then its id; at most `keep` of them (handed in at making, at least 2).
//! A slot is a LINE; or GONE, a line that was taken back: its text is not
//! in the value from that call on, the slot keeps its place and holds the
//! delete note; or ENDED, a line whose end has come: its place and its id
//! and nothing else. Over `keep`, the oldest slot leaves, whatever it is.
//! THE EDGE is the newest place the bound ever dropped. Nothing at or
//! under it is taken again, and it never moves back: so a line that was
//! held and taken back NEVER RETURNS, since its Gone slot leaves only as
//! the oldest, and then the edge is at or above it.
//!
//! MARKS are what is known of deletes of lines the value never held: the
//! delete note, by the note's time and then the line's id; at most `keep`
//! of them, the oldest leaves first, and one at or under the edge is
//! dropped. A mark shows a page nothing and takes no slot: a member that
//! sends deletes of ids nobody holds, for as long as it likes, pushes out
//! no line. While its mark is kept, the line is not taken if it comes.
//! THAT IS A LIMIT: a line the value never held can return when its mark
//! has left as the oldest of `keep`.
//!
//! A DELETE TAKES BACK A LINE DATED AT OR BEFORE THE NOTE, and one dated
//! before its line does nothing, in whichever order the two come: a note
//! that comes first gives the value no time for the line but its own. Of
//! two delete notes of one line the newer holds (the later time, and of
//! two of one time the larger id of the note), as of two pin notes.
//!
//! THE PIN. The holding pin note is kept, to be given on. The pinned line
//! is never the slot that leaves for the bound; it ends and is taken back
//! like any other. When the pin moves away from a slot at or under the
//! edge, that slot stood there for the pin alone and leaves at once. A
//! LIMIT: a line at or under the edge is not taken for being pinned (it
//! may be one that was taken back, and nothing is known of what the bound
//! dropped): of a pin that names one, a page reads the id and no line.
//!
//! THE END. Every call that changes the value is handed the time and
//! first turns the lines whose end has come ([`crate::room::line_end`],
//! as said when the line was taken) into Ended slots; nothing runs by
//! itself. What a page reads is asked with a time too and never shows an
//! ended line. An ended id that a held line names is known, not missing.
//! A LIMIT: a device that never held the ended line has no such slot; the
//! line is dropped by the judge if it comes, and its id stays missing
//! there.
//!
//! THE FLOOR is the lowest place the value was filled down to IN ORDER:
//! by a line handed in by itself, or by the lines that an answer gave in
//! their turn for what lies below the floor. What lies below it is asked
//! for from there down, so nothing between is passed by. A line that came
//! to stand below the floor otherwise (asked for by its id, or the pinned
//! line of a first answer, which goes before its turn) stands APART:
//! nothing is asked for its sake, a page is told that something is
//! missing above it, and the floor comes down past it in its time. The
//! floor is written (in the head), and never moves up.
//!
//! ASKING ([`HeldRoom::ask`]). WANTED: the ids that lines name and the
//! value does not know, what the newest lines name first; and before
//! them the pinned message's, while the value does not know it. With a
//! RANGE: the NEWEST GAP, from the slot below the lowest of the lines in
//! a row that name unknown messages, up to that line. A gap that an
//! answer left as it was is passed over, and the next is asked. With no
//! gap left: everything below the floor (of a value that took nothing in
//! order: everything, a FIRST ASK), once; that is the request
//! `crate::room::earlier` reads, and only an answer to that ask is
//! counted for it, once for each peer asked. With the edge set nothing
//! below the floor is asked, and what the lowest lines name is what the
//! bound dropped. What is remembered of asking counts only while the
//! floor and the ids missed are what they were, and until a peer comes
//! that was not asked ([`HeldRoom::peer_came`]). An ask goes to at most
//! `ROOM_ASK_PEERS` peers.
//!
//! ASKING ABOVE. A device that was away knows nothing of what came
//! meanwhile, and nothing it holds names it. So a device that COMES BACK
//! asks two things before every other, once each. It comes back when the
//! value is made again from its rows, and when a peer comes while it had
//! none; a peer that comes to a device that has one is asked nothing for
//! this. THE LINES ABOVE: a range from the slot that was the newest then,
//! up; its answer is taken like any other, the notes dated from that
//! slot's time on with it. THE NOTES ABOVE: a range from `ROOM_AWAY_MS`
//! before that slot's time, up, and no lines (`most` 0): a delete or a
//! pin made while the device was away can be dated before the newest line
//! it holds. (An ask of its own: an answer fills with lines first, and the
//! lines of that stretch are ones the device holds.) A value that holds
//! no slot asks neither: its first ask is everything.
//!
//! THE NOTES ABOVE ARE ASKED ON. An answer gives its delete notes the
//! newest first, and no more than it holds of them. So when an answer to
//! the notes' ask is FULL (`MAX_ANSWER_NOTES` notes), the ask is made
//! again with its upper end at the time of the oldest delete note that
//! answer gave, and so on down, until no answer is full or a full one
//! gives none that is older. Counted for that are the delete notes dated
//! inside the ask's range that the judge accepted, now or before: not
//! the pin note, which an answer gives out of its order. Only an answer
//! to the notes' ask that stands moves it, the first such that comes;
//! and none of a writer the caller knows nothing of yet.
//!
//! ANSWERING ([`HeldRoom::answer`]). Only what a page of the answerer
//! reads: a line that is held and has not ended. To a first ask the pin
//! note and the pinned line, before anything else. Then the wanted: the
//! line; of one that was taken back, the delete note. Then the range's
//! lines, from its newest end; and the notes DATED inside the range: the
//! pin note, then the delete notes in ONE order, the newest first and of
//! two of one time the one with the larger id, those of lines this device
//! held and those of lines it never held alike. No line after one that
//! did not go in (for `most`, the counts or the frame), and no note after
//! one that did not. WHOLE: nothing was left out. START: whole, of a
//! range with no `after`, by a device whose own state is Start.
//!
//! TAKING AN ANSWER ([`HeldRoom::take_answer`]). The caller hands the ask
//! back with it. Taken, as history, the notes before the lines: a line
//! whose id was wanted or whose place is inside the range; a note that
//! names a wanted id or is dated inside the range (a first ask's range
//! is everything). Nothing else ([`Why::NotAsked`]); and nothing of a
//! writer the caller knows nothing of ([`Why::UnknownWriter`]): it reads
//! of the writer and hands the answer in again, and only then is the
//! answer counted and does the floor come down. An answer taken twice
//! changes nothing the second time. IN THEIR TURN are the lines inside
//! a range that does not begin under the floor (an answer gives a range
//! from its newest end) that were not asked for by their ids, and of a
//! first answer not the line its pin note names: the floor comes down to
//! the lowest of them that is held.
//! Nothing is taken of the answer of a peer numbered `ROOM_ASK_PEERS` or
//! more: no ask went to it.
//! LIMITS: a note written while a device was away reaches it only
//! inside a range it asks. Of the delete notes of ONE millisecond the
//! notes' ask brings only as many as one answer holds. A peer can leave
//! notes out, and the notes' ask goes on from the first full answer that
//! came. The notes of a gap's range, and of what lies below the floor,
//! that one answer could not give are asked by nobody. And lines in a
//! gap that an answer filled from its newest end are asked on only while
//! the lowest that came names another.
//!
//! EVERY BOUND, and what holds it:
//! - slots (lines, Gone, Ended together): `keep`, by the oldest leaving;
//! - marks: `keep`, by the oldest leaving;
//! - the edge and the floor: one place each;
//! - the delete note of a Gone slot or a mark: one each; the pin note: one;
//! - the writers' rates: `ROOM_RATES`. A writer whose time has come is let
//!   go; a live line or note of one more writer is not taken ([`Why::Busy`]);
//! - what is remembered of asking: one request, and the ids missed when
//!   it was noted, at most `keep` times `MAX_ROOM_AFTER`;
//! - what is still to ask above: one place or one range;
//! - seen: nothing of its own. A line is seen while its slot is a Line or
//!   Ended; a note while it is the holding pin note or the note of a Gone
//!   slot or a mark. What could come again otherwise is stopped by a rule:
//!   the edge, [`Why::TakenBack`], [`Why::Older`].
//!
//! Each thing a writer has believed live costs its rate once and takes at
//! most one slot or one mark, so a member writing as fast as its rate
//! allows moves the bounds by nothing.
//!
//! ROWS. Row 0 is the head; every slot and every mark is one row, at the
//! lowest free number from 1; the head says the highest in use, so one
//! room is read alone by its numbers. A call that takes a line or a note
//! puts at most 2 rows and drops at most 2, and beyond those: one put for
//! each line that ended by the time handed in, and one drop for each mark
//! that a risen edge passed. An answer taken writes what its notes and
//! its lines write one by one, as one answer. NOT WRITTEN: the writers'
//! rates and what is remembered of asking. A value made again has every
//! writer with nothing on account (a burst is forgiven), has asked
//! nothing, and asks above first: its device comes back.
//!
//! TWO VALUES THAT TOOK THE SAME accepted lines and notes show a page the
//! same, in whatever order they came, WHILE NEITHER HAS DROPPED FOR ITS
//! BOUND. At the bound the order tells: a line taken back after it was
//! held keeps a slot, one taken back before it came keeps none.

use crate::clear::{room_line_id, room_note_id};
use crate::keys::PinnedKey;
use crate::room::{
    earlier, judge_line, judge_note, line_end, Arrival, Asked, Before, Dropped, Earlier, Judged,
    Pinned, Rate, Reception, Room, Standing,
};
use crate::wire::{
    pack, Account, RoomAnswer, RoomAsk, RoomDelete, RoomGone, RoomHead, RoomKept, RoomKey,
    RoomLine, RoomName, RoomNote, RoomNoteWhat, RoomRange, RoomRow, RoomRowWhat, MAX_ANSWER_NOTES,
    MAX_ROOM_WANTED, ROOM_ASK_PEERS, ROOM_AWAY_MS, ROOM_RATES,
};
use crate::Id;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// What the caller read of a writer, for the time of the line or the note
/// handed in with it: the key row at the version it names, the standing,
/// and the room's settings (`crate::room::Room`).
#[derive(Debug, Clone, Copy)]
pub struct Writer {
    pub key: PinnedKey,
    pub standing: Standing,
    pub admins_only: bool,
    pub wait_ms: u64,
    pub timer: u32,
}

/// A reason of the holder's own not to take what the judge accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// A line that the value knows was taken back.
    TakenBack,
    /// At or under the edge, or older than everything a full value holds.
    BeyondKept,
    /// Live, and `ROOM_RATES` other writers are on account.
    Busy,
    /// A note that is not newer than the one that holds.
    Older,
    /// A delete dated before the line it names.
    BeforeItsLine,
    /// A delete that names a note the value holds.
    NotALine,
    /// A delete of a line whose end has come.
    LineEnded,
    /// In an answer, and not what the ask it answers asked for.
    NotAsked,
    /// In an answer, by a writer of whom the caller knows nothing yet.
    UnknownWriter,
}

/// What became of a line or a note that was handed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Accepted, and kept: a line has its slot; a note holds.
    Kept,
    /// The judge dropped it.
    Dropped(Dropped),
    /// The judge accepted it, and the holder did not take it.
    Left(Why),
}

/// What the caller's store is to do after a call: the rows to put, and
/// the numbers of the rows to drop. No number is in both, and none is
/// there twice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Writes {
    pub put: Vec<RoomRow>,
    pub drop: Vec<u32>,
}

impl Writes {
    fn put(&mut self, row: RoomRow) {
        self.drop.retain(|n| *n != row.n);
        self.put.retain(|put| put.n != row.n);
        self.put.push(row);
    }

    fn dropped(&mut self, n: u32) {
        self.put.retain(|put| put.n != n);
        self.drop.push(n);
    }
}

/// The answer to a line or a note handed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Took {
    pub what: Outcome,
    /// Whether the device hands it to its neighbours.
    pub pass_on: bool,
    pub writes: Writes,
}

/// What became of an answer handed in: of each of its notes and of each
/// of its lines, in their order there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerTook {
    pub notes: Vec<Outcome>,
    pub lines: Vec<Outcome>,
    pub writes: Writes,
}

/// What the value remembers of its asking. In memory only.
#[derive(Debug, Clone, Default)]
struct Asking {
    /// What the value held when this was noted: its floor, and the ids
    /// it missed. While it holds otherwise, none of this counts.
    floor: Option<RoomKey>,
    missing: Vec<Id>,
    /// The request for what lies below the floor; and the peers
    /// asked whose answers were counted, a bit each by its number.
    request: Option<(Asked, u64)>,
    /// No gap at or above this place is asked for: an answer left the
    /// newest of them as it was.
    passed: Option<RoomKey>,
    /// The pinned message was asked for by this id.
    pin: Option<Id>,
}

/// What a device that came back has still to ask above (see the
/// module). In memory only.
#[derive(Debug, Clone, Copy, Default)]
enum Above {
    #[default]
    Nothing,
    /// The lines above this slot, the newest when it came back; and then
    /// the notes.
    Lines(RoomKey),
    /// The notes dated inside this range.
    Notes(RoomRange),
    /// They were asked: a full answer to that ask has the notes under it
    /// asked.
    Asked(RoomRange),
}

/// A line as a page reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown<'a> {
    pub id: Id,
    pub author: Account,
    pub at_ms: u64,
    pub text: &'a str,
    pub reply_to: Option<Id>,
    /// Something before this line is missing: it names a message the
    /// value does not know, and it is the lowest of the lines in a row
    /// that do. Never said of the lowest slot of all: what lies before
    /// that is [`HeldRoom::earlier`]'s to say.
    pub gap: bool,
}

#[derive(Debug, Clone)]
enum Slot {
    /// The line, and its end as said when it was taken.
    Line(RoomLine, Option<u64>),
    /// The delete note that holds, and its id.
    Gone(Id, RoomNote),
    Ended,
}

/// Everything a device holds of one public room. See the module.
#[derive(Debug, Clone)]
pub struct HeldRoom {
    name: RoomName,
    keep: u32,
    made_here: bool,
    /// Each with its row's number.
    slots: BTreeMap<RoomKey, (u32, Slot)>,
    /// By the note's time and the line's id: the row's number, the note's
    /// id, the note.
    marks: BTreeMap<RoomKey, (u32, Id, RoomNote)>,
    edge: Option<RoomKey>,
    floor: Option<RoomKey>,
    pin: Option<RoomNote>,
    // Made from those.
    pinned: Pinned,
    /// A slot's place by its line's id; a mark's by its line's id.
    ids: BTreeMap<Id, RoomKey>,
    marked: BTreeMap<Id, RoomKey>,
    /// The ids of the delete notes held.
    notes: BTreeSet<Id>,
    /// The Line slots that end, by their end.
    ends: BTreeSet<(u64, RoomKey)>,
    /// The highest row number in use, and the free ones under it.
    top: u32,
    free: BTreeSet<u32>,
    // In memory only.
    rates: BTreeMap<Account, Rate>,
    asking: Asking,
    above: Above,
}

impl HeldRoom {
    /// A room of which nothing is held yet, and its first row. `keep`: the
    /// most slots, and the most marks; at least 2 (`ROOM_KEEP` is the
    /// caller's default). `made_here`: this device made the room.
    pub fn new(name: RoomName, keep: u32, made_here: bool) -> (HeldRoom, Writes) {
        let room = HeldRoom {
            name,
            keep: keep.max(2),
            made_here,
            slots: BTreeMap::new(),
            marks: BTreeMap::new(),
            edge: None,
            floor: None,
            pin: None,
            pinned: Pinned::default(),
            ids: BTreeMap::new(),
            marked: BTreeMap::new(),
            notes: BTreeSet::new(),
            ends: BTreeSet::new(),
            top: 0,
            free: BTreeSet::new(),
            rates: BTreeMap::new(),
            asking: Asking::default(),
            above: Above::Nothing,
        };
        let writes = Writes {
            put: vec![room.head()],
            drop: vec![],
        };
        (room, writes)
    }

    /// The value again, from the rows written for the room `name`; rows of
    /// other rooms are passed over. None: the room has no head among them.
    pub fn from_rows(name: &RoomName, rows: impl IntoIterator<Item = RoomRow>) -> Option<HeldRoom> {
        let rows: Vec<RoomRow> = rows.into_iter().filter(|row| row.room == *name).collect();
        let head = rows.iter().find_map(|row| match &row.what {
            RoomRowWhat::Head(head) => Some(head.clone()),
            _ => None,
        })?;
        let (mut room, _) = HeldRoom::new(name.clone(), head.keep, head.made_here);
        room.edge = head.edge;
        room.floor = head.floor;
        room.top = head.top;
        room.free = (1..=head.top).collect();
        if let Some(note) = head.pin {
            room.pinned.take(&note.note);
            room.pin = Some(note);
        }
        for row in rows {
            room.free.remove(&row.n);
            match row.what {
                RoomRowWhat::Head(_) => {}
                RoomRowWhat::Line(kept) => {
                    room.ends.extend(kept.end.map(|end| (end, kept.key)));
                    room.ids.insert(kept.key.id, kept.key);
                    room.slots
                        .insert(kept.key, (row.n, Slot::Line(kept.line, kept.end)));
                }
                RoomRowWhat::Gone(gone) => {
                    room.ids.insert(gone.key.id, gone.key);
                    room.notes.insert(gone.note_id);
                    room.slots
                        .insert(gone.key, (row.n, Slot::Gone(gone.note_id, gone.note)));
                }
                RoomRowWhat::Ended(key) => {
                    room.ids.insert(key.id, key);
                    room.slots.insert(key, (row.n, Slot::Ended));
                }
                RoomRowWhat::Mark(mark) => {
                    room.marked.insert(mark.key.id, mark.key);
                    room.notes.insert(mark.note_id);
                    room.marks
                        .insert(mark.key, (row.n, mark.note_id, mark.note));
                }
            }
        }
        // (Made again, its device comes back.)
        room.above = room.back();
        Some(room)
    }

    /// Every row of the value, by its number: what a store holds that took
    /// every [`Writes`] the value answered.
    pub fn rows(&self) -> Vec<RoomRow> {
        let mut rows = vec![self.head()];
        rows.extend(
            self.slots
                .iter()
                .map(|(key, (n, slot))| self.slot_row(key, *n, slot)),
        );
        rows.extend(
            self.marks
                .iter()
                .map(|(key, (n, note_id, note))| self.mark_row(key, *n, note_id, note)),
        );
        rows.sort_by_key(|row| row.n);
        rows
    }

    // -------------------------------------------------------------- rows

    fn row(&self, n: u32, what: RoomRowWhat) -> RoomRow {
        RoomRow {
            room: self.name.clone(),
            n,
            what,
        }
    }

    fn head(&self) -> RoomRow {
        self.row(
            0,
            RoomRowWhat::Head(RoomHead {
                keep: self.keep,
                made_here: self.made_here,
                edge: self.edge,
                pin: self.pin.clone(),
                top: self.top,
                floor: self.floor,
            }),
        )
    }

    fn slot_row(&self, key: &RoomKey, n: u32, slot: &Slot) -> RoomRow {
        let what = match slot {
            Slot::Line(line, end) => RoomRowWhat::Line(RoomKept {
                key: *key,
                line: line.clone(),
                end: *end,
            }),
            Slot::Gone(note_id, note) => RoomRowWhat::Gone(RoomGone {
                key: *key,
                note_id: *note_id,
                note: note.clone(),
            }),
            Slot::Ended => RoomRowWhat::Ended(*key),
        };
        self.row(n, what)
    }

    fn mark_row(&self, key: &RoomKey, n: u32, note_id: &Id, note: &RoomNote) -> RoomRow {
        self.row(
            n,
            RoomRowWhat::Mark(RoomGone {
                key: *key,
                note_id: *note_id,
                note: note.clone(),
            }),
        )
    }

    /// The lowest free row number.
    fn number(&mut self) -> u32 {
        match self.free.pop_first() {
            Some(n) => n,
            None => {
                self.top += 1;
                self.top
            }
        }
    }

    /// A row is dropped and its number is free.
    fn release(&mut self, n: u32, writes: &mut Writes) {
        writes.dropped(n);
        if n < self.top {
            self.free.insert(n);
            return;
        }
        self.top -= 1;
        while self.free.remove(&self.top) {
            self.top -= 1;
        }
    }

    /// The head is written when it is not what it was before the call.
    fn close(&self, head: RoomRow, mut writes: Writes) -> Writes {
        let now = self.head();
        if now != head {
            writes.put(now);
        }
        writes
    }

    // ------------------------------------------------- slots and marks

    /// A slot stands at `key`, as row `n`: new, or in the place of what
    /// stood there.
    fn put_slot(&mut self, key: RoomKey, n: u32, slot: Slot, writes: &mut Writes) {
        writes.put(self.slot_row(&key, n, &slot));
        self.slots.insert(key, (n, slot));
    }

    /// A slot leaves, whatever it is: nothing of it stays.
    fn remove_slot(&mut self, key: &RoomKey, writes: &mut Writes) {
        let Some((n, slot)) = self.slots.remove(key) else {
            return;
        };
        self.ids.remove(&key.id);
        match slot {
            Slot::Line(_, Some(end)) => {
                self.ends.remove(&(end, *key));
            }
            Slot::Gone(note_id, _) => {
                self.notes.remove(&note_id);
            }
            _ => {}
        }
        self.release(n, writes);
    }

    fn remove_mark(&mut self, key: &RoomKey, writes: &mut Writes) {
        if let Some((n, note_id, _)) = self.marks.remove(key) {
            self.marked.remove(&key.id);
            self.notes.remove(&note_id);
            self.release(n, writes);
        }
    }

    /// Whether a mark may stand at `key`: above the edge, and not older
    /// than every one of a full set (it would leave as it comes).
    fn mark_fits(&self, key: &RoomKey) -> bool {
        let full = self.marks.len() >= self.keep as usize;
        !self.edge.is_some_and(|edge| *key <= edge)
            && !(full && self.marks.keys().next().is_some_and(|oldest| key < oldest))
    }

    /// A mark stands at `key`; of a full set the oldest leaves for it.
    fn put_mark(&mut self, key: RoomKey, note_id: Id, note: RoomNote, writes: &mut Writes) {
        if self.marks.len() >= self.keep as usize {
            if let Some(oldest) = self.marks.keys().next().copied() {
                self.remove_mark(&oldest, writes);
            }
        }
        let n = self.number();
        writes.put(self.mark_row(&key, n, &note_id, &note));
        self.marked.insert(key.id, key);
        self.notes.insert(note_id);
        self.marks.insert(key, (n, note_id, note));
    }

    /// The edge rises to `key`, and the marks it passes leave. (It never
    /// moves back: what calls this hands in a place above the edge. Every
    /// slot the bound may drop stands above it, and so does a line that is
    /// older than the oldest of a full value and not under the edge.)
    fn raise_edge(&mut self, key: RoomKey, writes: &mut Writes) {
        self.edge = Some(key);
        while let Some(mark) = self
            .marks
            .keys()
            .next()
            .copied()
            .filter(|mark| *mark <= key)
        {
            self.remove_mark(&mark, writes);
        }
    }

    /// The oldest slot that the bound may drop: never the pinned line's.
    fn oldest_unpinned(&self) -> Option<RoomKey> {
        self.slots
            .keys()
            .find(|key| Some(key.id) != self.pinned.message)
            .copied()
    }

    /// The lines whose end has come are lines no longer: their slots stay,
    /// bare.
    fn end_lines(&mut self, now_ms: u64, writes: &mut Writes) {
        while let Some((end, key)) = self.ends.first().copied().filter(|(end, _)| *end <= now_ms) {
            self.ends.remove(&(end, key));
            if let Some(n) = self.slots.get(&key).map(|(n, _)| *n) {
                self.put_slot(key, n, Slot::Ended, writes);
            }
        }
    }

    /// The line that was pinned is pinned no longer. A slot at or under
    /// the edge stood there for the pin alone: it leaves now, whatever it
    /// is, and the edge holds it out from then on.
    fn unpinned(&mut self, was: Id, writes: &mut Writes) {
        let under = |key: &RoomKey| self.edge.is_some_and(|edge| *key <= edge);
        if let Some(key) = self.ids.get(&was).copied().filter(under) {
            self.remove_slot(&key, writes);
        }
    }

    // ---------------------------------------------------------- taking in

    fn judged(
        &self,
        by: &Writer,
        arrival: Arrival,
        now_ms: u64,
        seen: bool,
        author: Account,
        judge: impl FnOnce(&Reception) -> Judged,
    ) -> Judged {
        judge(&Reception {
            room: Room {
                name: &self.name,
                admins_only: by.admins_only,
                wait_ms: by.wait_ms,
                timer: by.timer,
            },
            key: &by.key,
            standing: by.standing,
            arrival,
            now_ms,
            seen,
            rate: self.rates.get(&author).copied().unwrap_or_default(),
        })
    }

    /// Whether a writer's rate can be kept: it is on account, or a place
    /// is free once the writers whose time has come are let go.
    fn has_rate(&mut self, writer: Account, now_ms: u64) -> bool {
        if self.rates.contains_key(&writer) || self.rates.len() < ROOM_RATES {
            return true;
        }
        self.rates.retain(|_, rate| rate.clear_at_ms > now_ms);
        self.rates.len() < ROOM_RATES
    }

    /// Kept: and what came live costs its writer its rate (`rate`: as the
    /// judge said it is after this one). History costs nothing and takes
    /// no place on account.
    fn charged(&mut self, live: bool, writer: Account, rate: Rate) -> Outcome {
        if live {
            self.rates.insert(writer, rate);
        }
        Outcome::Kept
    }

    /// How many writers are on account just now: at most `ROOM_RATES`.
    pub fn on_account(&self) -> usize {
        self.rates.len()
    }

    /// The time is `now_ms`: the lines whose end has come are removed.
    /// (Every taking call does this first.)
    pub fn at(&mut self, now_ms: u64) -> Writes {
        let head = self.head();
        let mut writes = Writes::default();
        self.end_lines(now_ms, &mut writes);
        self.close(head, writes)
    }

    /// A line of the room reached this device. `by`: what the caller read
    /// of its author for its time.
    pub fn take_line(
        &mut self,
        line: &RoomLine,
        by: &Writer,
        arrival: Arrival,
        now_ms: u64,
    ) -> Took {
        let head = self.head();
        let mut writes = Writes::default();
        self.end_lines(now_ms, &mut writes);
        let what = self.line_in(line, by, arrival, now_ms, &mut writes);
        // (A line handed in by itself is in its order, by the caller's word.)
        if let Some(id) = room_line_id(&line.line)
            .ok()
            .filter(|_| what == Outcome::Kept)
        {
            self.reached(RoomKey {
                at_ms: line.line.at_ms,
                id,
            });
        }
        Took {
            what,
            pass_on: arrival == Arrival::Live && what == Outcome::Kept,
            writes: self.close(head, writes),
        }
    }

    /// A note on a message of the room reached this device.
    pub fn take_note(
        &mut self,
        note: &RoomNote,
        by: &Writer,
        arrival: Arrival,
        now_ms: u64,
    ) -> Took {
        let head = self.head();
        let mut writes = Writes::default();
        self.end_lines(now_ms, &mut writes);
        let what = self.note_in(note, by, arrival, now_ms, &mut writes);
        Took {
            what,
            pass_on: arrival == Arrival::Live && what == Outcome::Kept,
            writes: self.close(head, writes),
        }
    }

    fn line_in(
        &mut self,
        line: &RoomLine,
        by: &Writer,
        arrival: Arrival,
        now_ms: u64,
        writes: &mut Writes,
    ) -> Outcome {
        let author = line.line.author;
        let live = arrival == Arrival::Live;
        let id = room_line_id(&line.line);
        let held = id
            .as_ref()
            .ok()
            .and_then(|id| self.ids.get(id))
            .and_then(|key| self.slots.get(key))
            .map(|(_, slot)| slot);
        let seen = matches!(held, Some(Slot::Line(..) | Slot::Ended));
        let taken_back = matches!(held, Some(Slot::Gone(..)));
        let judged = self.judged(by, arrival, now_ms, seen, author, |at| judge_line(line, at));
        let (rate, id) = match (judged, id) {
            (Judged::Dropped(why), _) => return Outcome::Dropped(why),
            // (An accepted line has an id.)
            (Judged::Accepted(_), Err(why)) => return Outcome::Dropped(Dropped::Unsigned(why)),
            (Judged::Accepted(rate), Ok(id)) => (rate, id),
        };
        let key = RoomKey {
            at_ms: line.line.at_ms,
            id,
        };
        let mark = self.marked.get(&id).copied();
        if taken_back || mark.is_some_and(|mark| mark.at_ms >= key.at_ms) {
            return Outcome::Left(Why::TakenBack);
        }
        if self.edge.is_some_and(|edge| key <= edge) {
            return Outcome::Left(Why::BeyondKept);
        }
        // The slot that leaves for this one, where the value is full: the
        // oldest but the pinned line's, and never the pinned line itself.
        let full = self.slots.len() >= self.keep as usize;
        let oldest = self.oldest_unpinned().filter(|_| full);
        let pinned = self.pinned.message == Some(id);
        if !pinned && oldest.is_some_and(|oldest| key < oldest) {
            // (It would be the one to leave: the bound drops it as it comes.)
            self.raise_edge(key, writes);
            return Outcome::Left(Why::BeyondKept);
        }
        if live && !self.has_rate(author, now_ms) {
            return Outcome::Left(Why::Busy);
        }
        if let Some(oldest) = oldest {
            self.remove_slot(&oldest, writes);
            self.raise_edge(oldest, writes);
        }
        // (A delete dated before its line took back nothing: its mark goes.)
        if let Some(mark) = mark {
            self.remove_mark(&mark, writes);
        }
        let end = line_end(&line.line, by.timer);
        self.ends.extend(end.map(|end| (end, key)));
        self.ids.insert(id, key);
        let n = self.number();
        self.put_slot(key, n, Slot::Line(line.clone(), end), writes);
        self.charged(live, author, rate)
    }

    fn note_in(
        &mut self,
        note: &RoomNote,
        by: &Writer,
        arrival: Arrival,
        now_ms: u64,
        writes: &mut Writes,
    ) -> Outcome {
        let author = note.note.author;
        let live = arrival == Arrival::Live;
        let id = room_note_id(&note.note);
        let is_pin = |id: &Id| self.pin.is_some() && self.pinned.note == *id;
        let seen = id
            .as_ref()
            .is_ok_and(|id| self.notes.contains(id) || is_pin(id));
        let judged = self.judged(by, arrival, now_ms, seen, author, |at| judge_note(note, at));
        let (rate, id) = match (judged, id) {
            (Judged::Dropped(why), _) => return Outcome::Dropped(why),
            // (An accepted note has an id.)
            (Judged::Accepted(_), Err(why)) => return Outcome::Dropped(Dropped::Unsigned(why)),
            (Judged::Accepted(rate), Ok(id)) => (rate, id),
        };
        // NEWER: the later time, and of two of one time the larger id.
        let at_ms = note.note.at_ms;
        let newer = |held_at: u64, held: &Id| (at_ms, id) > (held_at, *held);
        // What the note changes, if it changes anything.
        enum Change {
            Pin(Pinned),
            /// The slot of the line it takes back.
            Slot(RoomKey),
            /// The mark it makes, and the one it takes the place of.
            Mark(RoomKey, Option<RoomKey>),
        }
        let change = match &note.note.what {
            RoomNoteWhat::Pin(_) => {
                let mut next = self.pinned;
                if !next.take(&note.note) {
                    return Outcome::Left(Why::Older);
                }
                Change::Pin(next)
            }
            RoomNoteWhat::Delete(RoomDelete { id: line, .. }) => {
                if self.notes.contains(line) || is_pin(line) {
                    return Outcome::Left(Why::NotALine);
                }
                let slot = self
                    .ids
                    .get(line)
                    .and_then(|key| Some((*key, &self.slots.get(key)?.1)));
                match slot {
                    Some((_, Slot::Ended)) => return Outcome::Left(Why::LineEnded),
                    Some((key, Slot::Line(..))) if at_ms < key.at_ms => {
                        return Outcome::Left(Why::BeforeItsLine)
                    }
                    Some((_, Slot::Gone(held, of))) if !newer(of.note.at_ms, held) => {
                        return Outcome::Left(Why::Older)
                    }
                    // A SLOT has the line: it turns to Gone in place.
                    Some((key, _)) => Change::Slot(key),
                    // NO SLOT has it: what is known of the delete is a mark.
                    None => {
                        let key = RoomKey { at_ms, id: *line };
                        let held = self.marked.get(line).copied();
                        let holds = held.and_then(|held| self.marks.get(&held));
                        if holds.is_some_and(|(_, held, of)| !newer(of.note.at_ms, held)) {
                            return Outcome::Left(Why::Older);
                        }
                        if held.is_none() && !self.mark_fits(&key) {
                            return Outcome::Left(Why::BeyondKept);
                        }
                        Change::Mark(key, held)
                    }
                }
            }
        };
        if live && !self.has_rate(author, now_ms) {
            return Outcome::Left(Why::Busy);
        }
        match change {
            Change::Pin(next) => {
                let was = std::mem::replace(&mut self.pinned, next).message;
                self.pin = Some(note.clone());
                if let Some(was) = was.filter(|was| Some(*was) != next.message) {
                    self.unpinned(was, writes);
                }
            }
            Change::Slot(key) => {
                if let Some((n, was)) = self.slots.remove(&key) {
                    match was {
                        Slot::Line(_, Some(end)) => {
                            self.ends.remove(&(end, key));
                        }
                        Slot::Gone(held, _) => {
                            self.notes.remove(&held);
                        }
                        _ => {}
                    }
                    self.notes.insert(id);
                    self.put_slot(key, n, Slot::Gone(id, note.clone()), writes);
                }
            }
            Change::Mark(key, held) => {
                if let Some(held) = held {
                    self.remove_mark(&held, writes);
                }
                self.put_mark(key, id, note.clone(), writes);
            }
        }
        self.charged(live, author, rate)
    }

    // ---------------------------------------------------------- the floor

    /// A line at `key` was taken in its order: the floor is there, or
    /// below.
    fn reached(&mut self, key: RoomKey) {
        if !self.floor.is_some_and(|floor| floor <= key) {
            self.floor = Some(key);
        }
    }

    /// Whether a slot at `key` stands apart: below the floor.
    fn apart(&self, key: &RoomKey) -> bool {
        !self.floor.is_some_and(|floor| floor <= *key)
    }

    /// The slots that do not stand apart, as [`HeldRoom::walk`] gives
    /// them.
    fn in_order(&self, now_ms: u64) -> impl Iterator<Item = (&RoomKey, Option<&RoomLine>, bool)> {
        self.walk(now_ms)
            .filter(move |(key, _, _)| !self.apart(key))
    }

    // ------------------------------------------------- what a page reads

    fn known(&self, id: &Id) -> bool {
        self.ids.contains_key(id) || self.marked.contains_key(id)
    }

    /// Every slot, the oldest first: its place; its line, if it is one
    /// that has not ended at `now_ms`; and whether that line NAMES A
    /// MESSAGE THE VALUE DOES NOT KNOW (no slot and no mark has it).
    ///
    /// With the edge set, the lowest slots up to the first line that
    /// names only known messages name nothing by this: what they name and
    /// the value does not know is what its own bound dropped.
    fn walk(&self, now_ms: u64) -> impl Iterator<Item = (&RoomKey, Option<&RoomLine>, bool)> {
        let mut dropped_below = self.edge.is_some();
        self.slots.iter().map(move |(key, (_, slot))| {
            let line = match slot {
                Slot::Line(line, end) if !end.is_some_and(|end| end <= now_ms) => Some(line),
                _ => None,
            };
            let names = line.is_some_and(|line| line.line.after.iter().any(|id| !self.known(id)));
            dropped_below &= line.is_none() || names;
            (key, line, names && !dropped_below)
        })
    }

    /// The room's lines at `now_ms`, in order. A line that was taken back
    /// or has ended is not there. SOMETHING IS MISSING before a line (its
    /// `gap`) that is the lowest of a row of lines that name unknown
    /// messages, and before the first line above what stands apart.
    pub fn lines(&self, now_ms: u64) -> Vec<Shown<'_>> {
        // Whether a slot stands below, and whether it is a line that names
        // an unknown message too.
        let mut below = None;
        // Slots stand apart below, and no line said so yet.
        let mut over_apart = false;
        let mut shown = vec![];
        for (key, line, names) in self.walk(now_ms) {
            let apart = self.apart(key);
            if let Some(line) = line {
                shown.push(Shown {
                    id: key.id,
                    author: line.line.author,
                    at_ms: key.at_ms,
                    text: &line.line.text,
                    reply_to: line.line.reply_to,
                    gap: (names && below == Some(false)) || (over_apart && !apart),
                });
                over_apart &= apart;
            }
            over_apart |= apart;
            below = Some(names);
        }
        shown
    }

    /// The pinned message's id, and its line if the value holds it at
    /// `now_ms`; none: nothing is pinned.
    pub fn pin(&self, now_ms: u64) -> Option<(Id, Option<Shown<'_>>)> {
        let id = self.pinned.message?;
        let line = self.lines(now_ms).into_iter().find(|line| line.id == id);
        Some((id, line))
    }

    /// What lies below the floor (`crate::room::earlier`).
    /// `peers`: the peers there are to ask.
    pub fn earlier(&self, peers: u32, now_ms: u64, wait_ms: u64) -> Earlier {
        let missing = self.missing(now_ms);
        let noted = self.asking(&missing);
        let known = Before {
            missing: !missing.is_empty(),
            made_here: self.made_here,
            peers,
            asked: noted.and_then(|noted| Some(noted.request?.0)),
            not_kept: self.edge.is_some(),
        };
        earlier(&known, now_ms, wait_ms)
    }

    // ---------------------------------------------------------- asking

    /// The ids that lines name and the value does not know (as `walk`
    /// says), each once, in the order of the ids. Not what a line that
    /// stands apart names.
    fn missing(&self, now_ms: u64) -> Vec<Id> {
        let mut ids: BTreeSet<Id> = BTreeSet::new();
        for (_, line, names) in self.in_order(now_ms) {
            if let Some(line) = line.filter(|_| names) {
                ids.extend(line.line.after.iter().filter(|id| !self.known(id)));
            }
        }
        ids.into_iter().collect()
    }

    /// What is remembered of asking, while the value holds what it held
    /// when that was noted.
    fn asking(&self, missing: &[Id]) -> Option<&Asking> {
        let noted = &self.asking;
        let stands = noted.floor == self.floor && noted.missing == missing;
        stands.then_some(noted)
    }

    /// The same, to note something in. What was noted while the value
    /// held otherwise is forgotten first.
    fn noting(&mut self, missing: Vec<Id>) -> &mut Asking {
        if self.asking(&missing).is_none() {
            self.asking = Asking {
                floor: self.floor,
                missing,
                ..Asking::default()
            };
        }
        &mut self.asking
    }

    /// The newest gap under `passed` (none: of all): from the slot below
    /// the lowest of the lines in a row that name unknown messages, up to
    /// that line. None among what stands apart, nor between that and the
    /// floor.
    fn gap(&self, now_ms: u64, passed: Option<RoomKey>) -> Option<RoomRange> {
        let mut below: Option<(RoomKey, bool)> = None;
        let mut newest = None;
        for (key, _, names) in self.in_order(now_ms) {
            if passed.is_some_and(|passed| *key >= passed) {
                break;
            }
            if let Some((after, false)) = below.filter(|_| names) {
                newest = Some(RoomRange {
                    after: Some(after),
                    before: *key,
                });
            }
            below = Some((*key, names));
        }
        newest
    }

    /// What to ask of the `peers` peers there are, at `now_ms`, for at
    /// most `most` lines: the caller sends it to each of them, to at most
    /// `ROOM_ASK_PEERS`, and hands it back with each answer
    /// ([`HeldRoom::take_answer`]). None: there is nothing to ask now.
    /// See the module.
    pub fn ask(&mut self, peers: u32, now_ms: u64, most: u32) -> Option<RoomAsk> {
        if peers == 0 {
            return None;
        }
        // ABOVE, before every other and once each: the lines, then the
        // notes' range that stands, which is asked with no lines.
        let above = match self.above {
            Above::Nothing | Above::Asked(_) => None,
            Above::Lines(newest) => {
                let since = RoomKey {
                    at_ms: newest.at_ms.saturating_sub(ROOM_AWAY_MS),
                    id: [0; 16],
                };
                self.above = Above::Notes(RoomRange {
                    after: Some(since),
                    before: RoomKey::LAST,
                });
                Some(RoomRange {
                    after: Some(newest),
                    before: RoomKey::LAST,
                })
            }
            Above::Notes(notes) => {
                self.above = Above::Asked(notes);
                return Some(RoomAsk {
                    room: self.name.clone(),
                    wanted: vec![],
                    range: Some(notes),
                    most: 0,
                });
            }
        };
        let missing = self.missing(now_ms);
        let noted = self.asking(&missing);
        let passed = noted.and_then(|noted| noted.passed);
        let request = noted.and_then(|noted| noted.request);
        let pin_asked = noted.and_then(|noted| noted.pin);
        // THE RANGE: above; else the newest gap; with none left, below the
        // floor, unless that was asked and no peer gave.
        let mut range = above.or_else(|| self.gap(now_ms, passed));
        let asked_below = request.is_some_and(|(asked, _)| asked.gave == 0);
        let below = range.is_none() && self.edge.is_none() && !asked_below;
        if below {
            range = Some(RoomRange {
                after: None,
                before: self.floor.unwrap_or(RoomKey::LAST),
            });
        }
        // THE WANTED: the pinned message; and with a range, what the lines
        // under `passed` name, the newest line's first.
        let pinned = self.pinned.message;
        let mut wanted: Vec<Id> = pinned
            .filter(|id| !self.known(id) && pin_asked != Some(*id))
            .into_iter()
            .collect();
        if range.is_some() {
            let lines: Vec<_> = self.in_order(now_ms).collect();
            for (key, line, names) in lines.into_iter().rev() {
                if passed.is_some_and(|passed| *key >= passed) {
                    continue;
                }
                let Some(line) = line.filter(|_| names) else {
                    continue;
                };
                for id in line.line.after.iter().filter(|id| !self.known(id)) {
                    if wanted.len() < MAX_ROOM_WANTED && !wanted.contains(id) {
                        wanted.push(*id);
                    }
                }
            }
        }
        if range.is_none() && wanted.is_empty() {
            return None;
        }
        if below {
            let asked = Asked {
                at_ms: now_ms,
                peers: peers.min(ROOM_ASK_PEERS),
                gave: 0,
                empty: 0,
                start: 0,
            };
            self.noting(missing).request = Some((asked, 0));
        }
        Some(RoomAsk {
            room: self.name.clone(),
            wanted,
            range,
            most,
        })
    }

    /// A peer came that was not asked: what was asked in vain may be
    /// asked again. `peers`: the peers there are now, this one with them.
    /// With this one alone the device had none: it comes back, and asks
    /// above first (see the module).
    pub fn peer_came(&mut self, peers: u32) {
        self.asking = Asking::default();
        if peers <= 1 {
            self.above = self.back();
        }
    }

    /// What a device that comes back has to ask above: of a value that
    /// holds no slot, nothing.
    fn back(&self) -> Above {
        let newest = self.slots.keys().next_back();
        newest.map_or(Above::Nothing, |newest| Above::Lines(*newest))
    }

    // ------------------------------------------------------- answering

    /// The answer to a peer's ask, from what a page of this device reads
    /// at `now_ms`. None: the ask is for another room. `peers` and
    /// `wait_ms` as for [`HeldRoom::earlier`], which `start` goes by. See
    /// the module.
    pub fn answer(
        &self,
        ask: &RoomAsk,
        peers: u32,
        now_ms: u64,
        wait_ms: u64,
    ) -> Option<RoomAnswer> {
        if ask.room != self.name {
            return None;
        }
        let mut giving = Giving {
            answer: RoomAnswer {
                room: self.name.clone(),
                notes: vec![],
                lines: vec![],
                whole: true,
                start: false,
            },
            most: ask.most as usize,
            given: BTreeSet::new(),
            no_lines: false,
            no_notes: false,
        };
        // A line as a page reads it: held, and not ended.
        let shown = |key: &RoomKey| match self.slots.get(key) {
            Some((_, Slot::Line(line, end))) if !end.is_some_and(|end| end <= now_ms) => Some(line),
            _ => None,
        };
        // To a first ask: the pin note and the pinned line.
        if ask.range == Some(RoomRange::ALL) {
            if let Some(note) = &self.pin {
                giving.note(self.pinned.note, note);
            }
            let pinned = self.pinned.message.and_then(|id| self.ids.get(&id));
            if let Some((key, line)) = pinned.and_then(|key| Some((key, shown(key)?))) {
                giving.line(key.id, line);
            }
        }
        // The wanted.
        for id in &ask.wanted {
            let slot = self
                .ids
                .get(id)
                .and_then(|key| Some((key, &self.slots.get(key)?.1)));
            match slot {
                Some((key, Slot::Line(..))) => {
                    if let Some(line) = shown(key) {
                        giving.line(*id, line);
                    }
                }
                Some((_, Slot::Gone(note_id, note))) => giving.note(*note_id, note),
                Some((_, Slot::Ended)) => {}
                None => {
                    let mark = self.marked.get(id).and_then(|key| self.marks.get(key));
                    if let Some((_, note_id, note)) = mark {
                        giving.note(*note_id, note);
                    }
                }
            }
        }
        if let Some(range) = ask.range {
            // The range's lines, from its newest end.
            let above = |key: &RoomKey| !range.after.is_some_and(|after| *key <= after);
            let inside = self.slots.range(..range.before).rev();
            for (key, _) in inside.take_while(|(key, _)| above(key)) {
                if let Some(line) = shown(key) {
                    giving.line(key.id, line);
                }
            }
            // The notes dated inside it.
            if let Some(note) = self
                .pin
                .as_ref()
                .filter(|note| range.dated(note.note.at_ms))
            {
                giving.note(self.pinned.note, note);
            }
            let of_gone = self.slots.values().filter_map(|(_, slot)| match slot {
                Slot::Gone(id, note) => Some((note.note.at_ms, *id, note)),
                _ => None,
            });
            let of_marks = self.marks.values();
            let of_marks = of_marks.map(|(_, id, note)| (note.note.at_ms, *id, note));
            let mut deletes: Vec<(u64, Id, &RoomNote)> = of_gone.chain(of_marks).collect();
            deletes.sort_by_key(|(at_ms, id, _)| Reverse((*at_ms, *id)));
            for (at_ms, id, note) in deletes {
                if range.dated(at_ms) {
                    giving.note(id, note);
                }
            }
        }
        let mut answer = giving.answer;
        answer.start = answer.whole
            && ask.range.is_some_and(|range| range.after.is_none())
            && self.earlier(peers, now_ms, wait_ms) == Earlier::Start;
        Some(answer)
    }

    // ------------------------------------------------ an answer taken

    /// The answer of peer number `from` (of the peers the ask went to,
    /// who are numbered from 0) to an ask this value made: the caller
    /// hands the ask back with it.
    /// `writer`: what the caller read of an author, by its account and
    /// key version, for a time; none: it knows nothing of it yet. See the
    /// module.
    pub fn take_answer(
        &mut self,
        ask: &RoomAsk,
        answer: &RoomAnswer,
        from: u32,
        now_ms: u64,
        writer: impl Fn(Account, u32, u64) -> Option<Writer>,
    ) -> AnswerTook {
        let head = self.head();
        let mut writes = Writes::default();
        self.end_lines(now_ms, &mut writes);
        // (No ask went to a peer numbered beyond `ROOM_ASK_PEERS`.)
        let ours = ask.room == self.name && answer.room == self.name && from < ROOM_ASK_PEERS;
        let wanted = |id: &Id| ours && ask.wanted.contains(id);
        let range = ask.range.filter(|_| ours);
        // Whether it answers the request that stands: the ask below the
        // floor, by a peer asked that was not counted yet.
        let missing = self.missing(now_ms);
        let below = RoomRange {
            after: None,
            before: self.floor.unwrap_or(RoomKey::LAST),
        };
        // Whether its range begins at the floor or above it: what it gives
        // from its newest end then comes down to the floor in order.
        let down = |range: &RoomRange| !self.floor.is_some_and(|floor| range.before < floor);
        let from_floor = range.filter(down);
        let request = self.asking(&missing).and_then(|noted| noted.request);
        let counts = range == Some(below)
            && request
                .is_some_and(|(asked, counted)| from < asked.peers && counted & (1 << from) == 0);
        let mut unknown = false;
        let mut notes = vec![];
        for note in &answer.notes {
            let signed = &note.note;
            let named =
                matches!(&signed.what, RoomNoteWhat::Delete(RoomDelete { id, .. }) if wanted(id));
            let asked = named || range.is_some_and(|range| range.dated(signed.at_ms));
            notes.push(if !asked {
                Outcome::Left(Why::NotAsked)
            } else if let Some(by) = writer(signed.author, signed.author_version, signed.at_ms) {
                self.note_in(note, &by, Arrival::History, now_ms, &mut writes)
            } else {
                unknown = true;
                Outcome::Left(Why::UnknownWriter)
            });
        }
        let mut lines = vec![];
        for line in &answer.lines {
            let signed = &line.line;
            let place = |id: Id| RoomKey {
                at_ms: signed.at_ms,
                id,
            };
            let asked = room_line_id(signed)
                .is_ok_and(|id| wanted(&id) || range.is_some_and(|range| range.holds(&place(id))));
            lines.push(if !asked {
                Outcome::Left(Why::NotAsked)
            } else if let Some(by) = writer(signed.author, signed.author_version, signed.at_ms) {
                self.line_in(line, &by, Arrival::History, now_ms, &mut writes)
            } else {
                unknown = true;
                Outcome::Left(Why::UnknownWriter)
            });
        }
        // Counted: as one that gave, or said where the room starts, or
        // had nothing.
        let kept = notes
            .iter()
            .chain(&lines)
            .any(|what| *what == Outcome::Kept);
        if let Some((asked, counted)) = self.asking.request.as_mut().filter(|_| counts && !unknown)
        {
            *counted |= 1 << from;
            if kept {
                asked.gave += 1;
            } else if answer.start {
                asked.start += 1;
            } else {
                asked.empty += 1;
            }
        }
        // IN THEIR TURN: the lines inside such a range that were not asked
        // for by their ids, and of a first answer not the one its pin note
        // names. The floor comes down to the lowest of them that is held.
        // (A line outside the range stands above the floor.)
        if let Some(range) = from_floor.filter(|_| !unknown) {
            let first = range == RoomRange::ALL;
            let pinned = |id: &Id| {
                let names = |note: &RoomNote| note.note.what == RoomNoteWhat::Pin(Some(*id));
                first && answer.notes.iter().any(names)
            };
            for line in &answer.lines {
                let Ok(id) = room_line_id(&line.line) else {
                    continue;
                };
                let key = RoomKey {
                    at_ms: line.line.at_ms,
                    id,
                };
                let its_turn = !wanted(&id) && !pinned(&id);
                if its_turn && self.ids.get(&id) == Some(&key) {
                    self.reached(key);
                }
            }
        }
        // THE NOTES ABOVE, ASKED ON: a full answer to their ask that stands
        // has the notes asked that are dated up to the oldest delete note
        // it gave, if that is older than the ask's upper end. Counted: the
        // delete notes dated inside the ask's range that the judge
        // accepted, now or before.
        if let Above::Asked(step) = self.above {
            let full = answer.notes.len() >= MAX_ANSWER_NOTES;
            let given = answer.notes.iter().zip(&notes).filter(|(note, what)| {
                let delete = matches!(note.note.what, RoomNoteWhat::Delete(_));
                let refused = matches!(what, Outcome::Dropped(why) if *why != Dropped::Seen);
                delete && step.dated(note.note.at_ms) && !refused
            });
            let oldest = given.map(|(note, _)| note.note.at_ms).min();
            let older = oldest.filter(|at_ms| *at_ms < step.before.at_ms);
            if let Some(at_ms) = older.filter(|_| range == Some(step) && full && !unknown) {
                let before = RoomKey {
                    at_ms,
                    id: [0xff; 16],
                };
                self.above = Above::Notes(RoomRange {
                    after: step.after,
                    before,
                });
            }
        }
        // A gap's ask that left the newest gap as it was: it is passed
        // over. And the pinned message was asked for by its id.
        let missing = self.missing(now_ms);
        let passed = self.asking(&missing).and_then(|noted| noted.passed);
        if let Some(asked) = range.filter(|_| !unknown) {
            if self.gap(now_ms, passed) == Some(asked) {
                self.noting(missing.clone()).passed = Some(asked.before);
            }
        }
        if let Some(id) = self.pinned.message.filter(|id| wanted(id) && !unknown) {
            self.noting(missing).pin = Some(id);
        }
        AnswerTook {
            notes,
            lines,
            writes: self.close(head, writes),
        }
    }
}

/// An answer as it is filled, held to its bounds: each thing goes in
/// once, and only while the answer still packs with it.
struct Giving {
    answer: RoomAnswer,
    /// The most lines.
    most: usize,
    /// The ids of the lines and the notes that went in, or were tried.
    given: BTreeSet<Id>,
    /// A line did not go in: no line after it does. And so for the notes.
    no_lines: bool,
    no_notes: bool,
}

impl Giving {
    fn line(&mut self, id: Id, line: &RoomLine) {
        if self.no_lines || !self.given.insert(id) {
            return;
        }
        if self.answer.lines.len() < self.most {
            self.answer.lines.push(line.clone());
            if pack(&self.answer).is_ok() {
                return;
            }
            self.answer.lines.pop();
        }
        self.no_lines = true;
        self.answer.whole = false;
    }

    fn note(&mut self, id: Id, note: &RoomNote) {
        if self.no_notes || !self.given.insert(id) {
            return;
        }
        self.answer.notes.push(note.clone());
        if pack(&self.answer).is_ok() {
            return;
        }
        self.answer.notes.pop();
        self.no_notes = true;
        self.answer.whole = false;
    }
}
