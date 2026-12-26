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
//! that was not asked ([`HeldRoom::peer_came`]).
//!
//! ANSWERING ([`HeldRoom::answer`]). Only what a page of the answerer
//! reads: a line that is held and has not ended. To a first ask the pin
//! note and the pinned line, before anything else. Then the wanted: the
//! line; of one that was taken back, the delete note. Then the range's
//! lines, from its newest end; and the notes DATED inside the range: the
//! pin note, the delete notes of lines this device held, those of lines
//! it never held, each kind the newest first. No line after one that did
//! not go in (for `most`, the counts or the frame), and no note after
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
//! the lowest of them that is held. A line OUTSIDE what was asked brings
//! no floor down, though the value holds it: any peer could else answer
//! a gap's ask with a line that stands apart, and what lies between it
//! and the floor, which nobody asked for, would be read as filled.
//! A LIMIT: lines in a gap that an answer filled from its newest end are
//! asked on only while the lowest that came names another.
//!
//! THE CEILING, AND THE NOTES MADE SINCE ([`HeldRoom::ask_notes`]). A
//! note is dated when it is MADE, not where its line stands: a delete
//! made today of last week's line is dated today, where no gap is and
//! nothing below the floor reaches. A device that was there took it as
//! it was written. One that was away asks for it, of whoever kept it:
//! a note is its author's by its signature and its right is the chain's
//! word, so it is believed from any peer, and its author need not be
//! there.
//! THE CEILING is a time, written in the head: the notes dated up to it
//! were asked for and given. A ROUND of asking begins once after the
//! value is made or made again, and once after each
//! [`HeldRoom::peer_came`]: an ask for the NOTES ALONE (`RoomAsk::most`
//! 0) from the ceiling's time on; with no ceiling yet, from the
//! beginning. It is asked when a peer comes, never by a clock: the value
//! is handed no time for it.
//! ANSWERED ([`HeldRoom::answer`]) with the notes inside the stretch
//! (`RoomRange::noted`), the pin note, the delete notes of lines held
//! and those of lines never held alike: THE NEWEST FIRST, WHATEVER THEY
//! ARE, and no line. (To an ask that asks for lines too the notes go by
//! their kind, as said above. That order cannot be given on: an answer
//! cut among the deletes of held lines would be followed from there
//! down, and every mark dated above the cut would be passed by. So what
//! is given on is in ONE order, by the notes' places, and the cut is a
//! place.)
//! TAKEN ([`HeldRoom::take_answer`]) as history, each note judged like
//! any other. No line of such an answer is taken for its stretch, and
//! none is in its turn. EACH PEER IS FOLLOWED BY ITSELF: an answer of
//! `MAX_ANSWER_NOTES` notes may have more under it, and what became of
//! it says the next ask FOR THAT PEER ([`AnswerTook::more`]): the same
//! stretch, up to the place of the lowest note it gave. An answer of
//! fewer: that peer is DONE. A peer is asked at most `ROOM_NOTE_PAGES`
//! times in a round, which is every note an honest peer can hold; one
//! that still gives a full answer then is left. A peer that was not
//! asked is not followed and not counted.
//! THE CEILING RISES only when a peer is done: to the time of the newest
//! note that peer gave in the round which the judge believed (now, or
//! when the device first took it), less the judge's own window
//! (`ROOM_LIVE_WINDOW_MS`: a note dated that much before another may
//! still be on its way as it is written). IT IS CAPPED BY THE DEVICE'S
//! OWN TIME: a note dated later than the time the answer is taken at
//! counts as dated then, so a writer whose clock runs ahead puts no
//! ceiling above that time less the window, where a note may still be
//! on its way. A note outside what was asked is not judged and raises
//! nothing, whatever its date. A note dated later than the time handed
//! in and the window is refused by the judge, as history too
//! (`crate::room`): it raises nothing, and no ceiling stands above the
//! time an answer was taken at, less the window. NEVER ON A WORD THAT
//! NOTHING IS NEW: two devices that come back together and ask each
//! other first leave each other's ceiling where it was, and the peer
//! that has the notes is asked from there. It never moves back.
//! LIMITS. IF EVERY PEER ASKED IN ONE COMING-BACK LEAVES A NOTE OUT AND
//! ONE OF THEM GIVES A NEWER TRUE NOTE, LATER PEERS ARE NOT ASKED FOR
//! IT. A device learns only of the notes that a peer it asks kept: the
//! pin note that holds, and the deletes that its slots and its marks
//! hold. Of a peer that keeps more than a device of `ROOM_KEEP` can, the
//! oldest are not asked for. And the notes dated within the window under
//! the ceiling's note, or under the time it was taken at if that is
//! earlier, are given again in every round.
//!
//! THE LINES WRITTEN SINCE ([`HeldRoom::ask_newer`]). A line names the
//! lines before it, so a device learns that lines are missing as soon as
//! ONE newer line comes. If nobody writes after, none comes: no gap is
//! known, and nothing below the floor reaches above the newest slot. So
//! once after the value is made or made again, and once after each
//! [`HeldRoom::peer_came`], it asks for WHAT STANDS ABOVE ITS NEWEST
//! SLOT: an ask like any other, with a stretch and no ids, answered and
//! taken as any other is. The answer gives the stretch from its newest
//! end. Where more was written than an answer holds, the lowest line
//! that came names one the device does not hold: that is a gap, and
//! [`HeldRoom::ask`] asks it down as it does every gap. A value with no
//! slot asks nothing here: its first ask is for everything. It is asked
//! when a peer comes, never by a clock.
//! LIMITS. A peer can leave lines out, as in any answer; the next peer
//! that comes is asked again. A line dated under the newest slot (one
//! writer's clock may be ahead of another's by the judge's window) is
//! not in the stretch: it comes when a line that came names it. And a
//! gap is known only by what lines name: under a line that names
//! nothing, nothing is asked.
//!
//! EVERY BOUND, and what holds it:
//! - slots (lines, Gone, Ended together): `keep`, by the oldest leaving;
//! - marks: `keep`, by the oldest leaving;
//! - the edge and the floor: one place each; the ceiling: one time;
//! - the round of asking for notes: of each of at most `ROOM_ASK_PEERS`
//!   peers, three numbers; whether the lines written since were asked
//!   for: one bit;
//! - the delete note of a Gone slot or a mark: one each; the pin note: one;
//! - the writers' rates: `ROOM_RATES`. A writer whose time has come is let
//!   go; a live line or note of one more writer is not taken ([`Why::Busy`]);
//! - what is remembered of asking: one request, and the ids missed when
//!   it was noted, at most `keep` times `MAX_ROOM_AFTER`;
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
//! rates, what is remembered of asking, the round of asking for notes,
//! and whether the lines written since were asked for. A value made
//! again has every writer with nothing on account (a burst is forgiven),
//! and has asked nothing: its round is to begin, and it asks for the
//! lines written since.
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
    MAX_ROOM_WANTED, ROOM_ASK_PEERS, ROOM_LIVE_WINDOW_MS, ROOM_NOTE_PAGES, ROOM_RATES,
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
    /// The next ask FOR THE PEER THAT GAVE THIS ANSWER, and for no other:
    /// it answered an ask for notes alone with as many as an answer
    /// holds, and may hold more under the last. The caller sends it to
    /// that peer, and hands it back with the peer's answer.
    pub more: Option<RoomAsk>,
}

/// A round of asking for the notes made since. In memory only.
#[derive(Debug, Clone)]
struct Round {
    /// Where its asks begin: the ceiling's time when the round began.
    after: RoomKey,
    /// How many peers were asked: at most `ROOM_ASK_PEERS`.
    peers: u32,
    /// What each of them gave, by its number.
    gave: BTreeMap<u32, Gave>,
}

/// What one peer gave in a round.
#[derive(Debug, Clone, Copy, Default)]
struct Gave {
    /// Its answers that were counted, and where the lowest of them ended
    /// (the `before` of its ask): an answer to an ask that does not end
    /// lower was counted before.
    pages: u32,
    before: Option<RoomKey>,
    /// The time of the newest believed note among them.
    newest: Option<u64>,
}

/// Whether the judge accepted a note that was asked for, of a writer the
/// caller knows: now, or when the device first took it. (What the holder
/// left for a reason of its own, the judge had accepted.)
fn believed(what: &Outcome) -> bool {
    match what {
        Outcome::Kept | Outcome::Left(_) | Outcome::Dropped(Dropped::Seen) => true,
        Outcome::Dropped(_) => false,
    }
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
    ceiling: Option<u64>,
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
    /// None: the round of asking for notes is to begin.
    round: Option<Round>,
    /// The lines written since were asked for, since a peer last came.
    newer: bool,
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
            ceiling: None,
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
            round: None,
            newer: false,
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
        room.ceiling = head.ceiling;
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
                ceiling: self.ceiling,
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
    /// most `most` lines: the caller sends it to each of them, and hands
    /// it back with each answer ([`HeldRoom::take_answer`]). None: there
    /// is nothing to ask now. See the module.
    pub fn ask(&mut self, peers: u32, now_ms: u64, most: u32) -> Option<RoomAsk> {
        if peers == 0 {
            return None;
        }
        let missing = self.missing(now_ms);
        let noted = self.asking(&missing);
        let passed = noted.and_then(|noted| noted.passed);
        let request = noted.and_then(|noted| noted.request);
        let pin_asked = noted.and_then(|noted| noted.pin);
        // THE RANGE: the newest gap; with none left, below the floor, unless
        // that was asked and no peer gave.
        let mut range = self.gap(now_ms, passed);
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
    /// asked again, a round of asking for notes is to begin, and the
    /// lines written since are to be asked for.
    pub fn peer_came(&mut self) {
        self.asking = Asking::default();
        self.round = None;
        self.newer = false;
    }

    // ---------------------------------------------- the lines written since

    /// WHAT WAS WRITTEN WHILE THIS DEVICE WAS AWAY: what to ask of the
    /// `peers` peers there are for the lines that stand above its newest
    /// slot, at most `most` of them. Once after the value is made or made
    /// again, and once after each [`HeldRoom::peer_came`]. None: it was
    /// asked; or there is nobody to ask, or no line is asked for (`most`
    /// 0), and then it is not asked; or the value has no slot, and
    /// [`HeldRoom::ask`] asks for everything. The caller sends it to each
    /// peer and hands it back with each answer
    /// ([`HeldRoom::take_answer`]); what an answer leaves missing below
    /// its lowest line, [`HeldRoom::ask`] asks. It is handed no time. See
    /// the module.
    pub fn ask_newer(&mut self, peers: u32, most: u32) -> Option<RoomAsk> {
        if peers == 0 || most == 0 || self.newer {
            return None;
        }
        let newest = *self.slots.keys().next_back()?;
        self.newer = true;
        Some(RoomAsk {
            room: self.name.clone(),
            wanted: vec![],
            range: Some(RoomRange {
                after: Some(newest),
                before: RoomKey::LAST,
            }),
            most,
        })
    }

    // ------------------------------------------------ the notes made since

    /// The ask for the notes alone that stand from `after` up to the
    /// place `before`.
    fn notes_ask(&self, after: RoomKey, before: RoomKey) -> RoomAsk {
        RoomAsk {
            room: self.name.clone(),
            wanted: vec![],
            range: Some(RoomRange {
                after: Some(after),
                before,
            }),
            most: 0,
        }
    }

    /// A ROUND BEGINS: what to ask of the `peers` peers there are for the
    /// notes made since this device was last given them. Once after the
    /// value is made or made again, and once after each
    /// [`HeldRoom::peer_came`]. None: the round was begun, or there is
    /// nobody to ask (and then none is begun). The caller sends it to
    /// each peer and hands it back with each answer
    /// ([`HeldRoom::take_answer`]), and sends what an answer's
    /// [`AnswerTook::more`] says to the peer that gave that answer. It is
    /// handed no time: nothing here goes by a clock. See the module.
    pub fn ask_notes(&mut self, peers: u32) -> Option<RoomAsk> {
        if peers == 0 || self.round.is_some() {
            return None;
        }
        let after = RoomKey {
            at_ms: self.ceiling.unwrap_or(0),
            id: [0; 16],
        };
        self.round = Some(Round {
            after,
            peers: peers.min(ROOM_ASK_PEERS),
            gave: BTreeMap::new(),
        });
        Some(self.notes_ask(after, RoomKey::LAST))
    }

    /// An answer was taken at `now_ms`, and nothing of it is by a writer
    /// the caller does not know: what it is to the round. `took`: what
    /// became of its notes. If it answers an ask of the round, by a peer
    /// asked, it is counted for that peer; the ceiling rises if the peer
    /// is done; and what is answered here is the next ask for that peer,
    /// if it may hold more.
    fn round_took(
        &mut self,
        ask: &RoomAsk,
        answer: &RoomAnswer,
        from: u32,
        took: &[Outcome],
        now_ms: u64,
    ) -> Option<RoomAsk> {
        let range = ask.range?;
        let round = self.round.as_mut()?;
        let of_round = ask.most == 0 && range.after == Some(round.after) && from < round.peers;
        if !of_round {
            return None;
        }
        // Of the notes it gave that stand inside what was asked: the
        // lowest place, and the time of the newest that is believed. (No
        // other note was judged, and no other counts for anything.)
        let mut lowest: Option<(u64, Id)> = None;
        let mut newest: Option<u64> = None;
        for (note, what) in answer.notes.iter().zip(took) {
            let at_ms = note.note.at_ms;
            let inside = |id: &Id| range.noted(at_ms, id);
            let Some(id) = room_note_id(&note.note).ok().filter(inside) else {
                continue;
            };
            lowest = Some(lowest.map_or((at_ms, id), |lowest| lowest.min((at_ms, id))));
            if believed(what) {
                newest = newest.max(Some(at_ms));
            }
        }
        let after = round.after;
        let gave = round.gave.entry(from).or_default();
        if !gave.before.is_some_and(|counted| counted <= range.before) {
            gave.pages += 1;
            gave.before = Some(range.before);
        }
        gave.newest = gave.newest.max(newest);
        let gave = *gave;
        if answer.notes.len() < MAX_ANSWER_NOTES {
            // THE PEER IS DONE: the ceiling rises to the newest believed
            // note it gave, or to the time this answer is taken at if
            // that is earlier, less the judge's window. (A note that had
            // not reached the peer when it answered is dated, by an honest
            // clock, no earlier than this device's time less the window:
            // above that, a note still on its way would be passed by.) It
            // never moves back.
            let to = gave.newest?.min(now_ms).saturating_sub(ROOM_LIVE_WINDOW_MS);
            if !self.ceiling.is_some_and(|ceiling| ceiling >= to) {
                self.ceiling = Some(to);
            }
            return None;
        }
        // A FULL ANSWER: the peer is asked on under the lowest note it
        // gave that was asked for (which stands under where this ask
        // ended), unless it was asked as often as a round asks one peer.
        let (at_ms, id) = lowest?;
        if gave.pages >= ROOM_NOTE_PAGES {
            return None;
        }
        Some(self.notes_ask(after, RoomKey { at_ms, id }))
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
            let notes_alone = ask.most == 0;
            // The range's lines, from its newest end. An ask for notes
            // alone asks for none.
            if !notes_alone {
                let above = |key: &RoomKey| !range.after.is_some_and(|after| *key <= after);
                let inside = self.slots.range(..range.before).rev();
                for (key, _) in inside.take_while(|(key, _)| above(key)) {
                    if let Some(line) = shown(key) {
                        giving.line(key.id, line);
                    }
                }
            }
            // The notes, by their kind: the pin note, the delete notes of
            // lines this device held, those of lines it never held, each
            // kind the newest first.
            let pin = self.pin.as_ref();
            let pin = pin.map(|note| (note.note.at_ms, self.pinned.note, note));
            let of_gone = self.slots.values().filter_map(|(_, slot)| match slot {
                Slot::Gone(id, note) => Some((note.note.at_ms, *id, note)),
                _ => None,
            });
            let mut gone: Vec<(u64, Id, &RoomNote)> = of_gone.collect();
            gone.sort_by_key(|(at_ms, id, _)| Reverse((*at_ms, *id)));
            let marks = self.marks.values().rev();
            let marks = marks.map(|(_, id, note)| (note.note.at_ms, *id, note));
            let by_kind = pin.into_iter().chain(gone).chain(marks);
            if notes_alone {
                // Those inside the stretch by their places, in the one
                // order of those places: the newest first, whatever they
                // are. (An answer that is cut is followed from its last
                // note down, which is right in that order alone.)
                let inside = by_kind.filter(|(at_ms, id, _)| range.noted(*at_ms, id));
                let mut notes: Vec<(u64, Id, &RoomNote)> = inside.collect();
                notes.sort_by_key(|(at_ms, id, _)| Reverse((*at_ms, *id)));
                for (_, id, note) in notes {
                    giving.note(id, note);
                }
            } else {
                // Those dated inside it.
                for (at_ms, id, note) in by_kind {
                    if range.dated(at_ms) {
                        giving.note(id, note);
                    }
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

    /// The answer of peer number `from` (of the peers the ask went to) to
    /// an ask this value made: the caller hands the ask back with it.
    /// `writer`: what the caller read of an author, by its account and
    /// key version, for a time; none: it knows nothing of it yet. Of an
    /// answer to an ask for notes alone, what became of it says the next
    /// ask for that same peer ([`AnswerTook::more`]). See the module.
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
        let ours = ask.room == self.name && answer.room == self.name;
        let wanted = |id: &Id| ours && ask.wanted.contains(id);
        let range = ask.range.filter(|_| ours);
        // An ask for notes alone: its stretch is of the notes, by their
        // places, and no line is asked for by it.
        let notes_alone = ask.most == 0;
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
        let from_floor = range.filter(down).filter(|_| !notes_alone);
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
            let inside = |range: RoomRange| {
                if notes_alone {
                    room_note_id(signed).is_ok_and(|id| range.noted(signed.at_ms, &id))
                } else {
                    range.dated(signed.at_ms)
                }
            };
            let asked = named || range.is_some_and(inside);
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
            let stretch = range.filter(|_| !notes_alone);
            let asked = room_line_id(signed).is_ok_and(|id| {
                wanted(&id) || stretch.is_some_and(|range| range.holds(&place(id)))
            });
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
        // A line outside the range was not asked for and brings no floor
        // down, though the value holds it: one that stands apart, given
        // for a gap's ask, would else be read as filled in order.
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
                let its_turn = range.holds(&key) && !wanted(&id) && !pinned(&id);
                if its_turn && self.ids.get(&id) == Some(&key) {
                    self.reached(key);
                }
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
        // The round of asking for notes: counted, like everything above,
        // only once the caller knows of every writer in the answer.
        let more = if ours && !unknown {
            self.round_took(ask, answer, from, &notes, now_ms)
        } else {
            None
        };
        AnswerTook {
            notes,
            lines,
            writes: self.close(head, writes),
            more,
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
