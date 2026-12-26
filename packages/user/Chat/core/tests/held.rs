//! The room a device keeps (`chat_core::held`): what is taken and what is
//! passed on, the bound and the edge, lines taken back and deletes that
//! come before their lines, the pin, the end, what a page reads, and that
//! the value made again from its rows is the value; then asking for a
//! room's earlier messages, answering, and an answer taken; the ceiling,
//! with the round of asking for the notes made since; and asking for the
//! lines written since.

mod common;
use chat_core::clear::{
    make_room_line, make_room_note, room_line_id, room_line_id_of, room_line_signed, room_note_id,
    ClearError,
};
use chat_core::held::{HeldRoom, Outcome, Shown, Why, Writer, Writes};
use chat_core::room::{missing, Arrival, Dropped, Earlier, Standing, RIGHT_DELETE, RIGHT_PIN};
use chat_core::schema::{self, Carrier, ChatWire, Messages};
use chat_core::wire::*;
use chat_core::{Id, Identity};
use common::*;
use std::collections::BTreeMap;
use Arrival::{History, Live};

/// The time of these tests, a second of it, an hour before it (what is
/// dated then comes as history), and how long a request waits.
const NOW: u64 = 1_700_000_000_000;
const S: u64 = 1000;
const THEN: u64 = NOW - 3600 * S;
const WAIT: u64 = 15 * S;
const KEPT: Outcome = Outcome::Kept;

fn left(why: Why) -> (Outcome, bool) {
    (Outcome::Left(why), false)
}

fn dropped(why: Dropped) -> (Outcome, bool) {
    (Outcome::Dropped(why), false)
}

fn lobby() -> &'static RoomName {
    named("lobby")
}

/// What the caller read of a writer: a member since long with these
/// rights, in a room with no timer.
fn reads(who: &Who, rights: u32) -> Writer {
    Writer {
        key: who.pin(),
        standing: Standing {
            member: true,
            joined_ms: 0,
            removed: false,
            rights,
        },
        admins_only: false,
        wait_ms: 0,
        timer: 0,
    }
}

/// A line of `who` in the lobby. `n` tells its lines apart and is its text.
fn lined(
    who: &Who,
    n: u16,
    at_ms: u64,
    expire: u32,
    reply_to: Option<Id>,
    after: &[Id],
) -> RoomLine {
    let mut salt = [0; 16];
    salt[..2].copy_from_slice(&n.to_le_bytes());
    make_room_line(
        &who.id,
        lobby(),
        salt,
        who.account,
        who.version,
        at_ms,
        expire,
        &n.to_string(),
        reply_to,
        after,
    )
    .unwrap()
}

fn line(who: &Who, n: u16, at_ms: u64, after: &[Id]) -> RoomLine {
    lined(who, n, at_ms, 0, None, after)
}

fn id(line: &RoomLine) -> Id {
    room_line_id(&line.line).unwrap()
}

fn key(line: &RoomLine) -> RoomKey {
    RoomKey {
        at_ms: line.line.at_ms,
        id: id(line),
    }
}

fn note(who: &Who, at_ms: u64, what: RoomNoteWhat) -> RoomNote {
    make_room_note(&who.id, lobby(), who.account, who.version, at_ms, what).unwrap()
}

fn note_id(note: &RoomNote) -> Id {
    room_note_id(&note.note).unwrap()
}

/// The line's own author takes it back.
fn own_delete(who: &Who, at_ms: u64, of: &RoomLine) -> RoomNote {
    let what = RoomDelete {
        id: id(of),
        signed: Some(room_line_signed(&of.line).unwrap()),
    };
    note(who, at_ms, RoomNoteWhat::Delete(what))
}

/// A holder of the right takes back whatever has this id.
fn delete(who: &Who, at_ms: u64, id: Id) -> RoomNote {
    note(
        who,
        at_ms,
        RoomNoteWhat::Delete(RoomDelete { id, signed: None }),
    )
}

fn pin(who: &Who, at_ms: u64, message: Option<Id>) -> RoomNote {
    note(who, at_ms, RoomNoteWhat::Pin(message))
}

/// A device: the value, and a store that does what each call says to write.
struct Device {
    room: HeldRoom,
    store: BTreeMap<u32, RoomRow>,
}

impl Device {
    fn new(keep: u32, made_here: bool) -> Device {
        Device::of(lobby(), keep, made_here)
    }

    fn of(room: &RoomName, keep: u32, made_here: bool) -> Device {
        let (room, writes) = HeldRoom::new(room.clone(), keep, made_here);
        let mut device = Device {
            room,
            store: BTreeMap::new(),
        };
        device.write(writes);
        device
    }

    fn write(&mut self, writes: Writes) {
        // No row's number is said twice in one answer, to put or to drop.
        let mut numbers: Vec<u32> = writes.put.iter().map(|row| row.n).collect();
        numbers.extend(&writes.drop);
        numbers.sort();
        assert!(numbers.windows(2).all(|two| two[0] != two[1]), "{writes:?}");
        for n in writes.drop {
            self.store.remove(&n);
        }
        for row in writes.put {
            self.store.insert(row.n, row);
        }
    }

    fn line(&mut self, line: &RoomLine, by: &Writer, how: Arrival, now: u64) -> (Outcome, bool) {
        let took = self.room.take_line(line, by, how, now);
        self.write(took.writes);
        (took.what, took.pass_on)
    }

    fn note(&mut self, note: &RoomNote, by: &Writer, how: Arrival, now: u64) -> (Outcome, bool) {
        let took = self.room.take_note(note, by, how, now);
        self.write(took.writes);
        (took.what, took.pass_on)
    }

    /// The lines a page reads, as the numbers that are their texts.
    fn shown(&self, now: u64) -> Vec<u16> {
        self.room
            .lines(now)
            .iter()
            .map(|line| line.text.parse().unwrap())
            .collect()
    }

    /// The pinned id, and the pinned line's number if a page reads it.
    fn pinned(&self, now: u64) -> Option<(Id, Option<u16>)> {
        let (id, line) = self.room.pin(now)?;
        Some((id, line.map(|line| line.text.parse().unwrap())))
    }

    fn stored(&self) -> Vec<RoomRow> {
        self.store.values().cloned().collect()
    }

    fn head(&self) -> RoomHead {
        match &self.store[&0].what {
            RoomRowWhat::Head(head) => head.clone(),
            other => panic!("row 0 is {other:?}"),
        }
    }

    /// The kinds of the rows in the store, by their numbers.
    fn kinds(&self) -> String {
        let kinds: Vec<&str> = self
            .store
            .values()
            .map(|row| match row.what {
                RoomRowWhat::Head(_) => "head",
                RoomRowWhat::Line(_) => "line",
                RoomRowWhat::Gone(_) => "gone",
                RoomRowWhat::Ended(_) => "ended",
                RoomRowWhat::Mark(_) => "mark",
            })
            .collect();
        kinds.join(" ")
    }

    fn count(&self, kind: &str) -> usize {
        self.kinds().split(' ').filter(|of| *of == kind).count()
    }
}

/// The tests' own generator: the same numbers every run.
struct Draw(u64);

impl Draw {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[test]
fn a_line_is_kept_and_read_in_its_order_and_only_what_came_live_is_passed_on() {
    let (alice, bob) = (who(1), who(2));
    let (by_alice, by_bob) = (reads(&alice, 0), reads(&bob, 0));
    let mut device = Device::new(8, false);
    let a = line(&alice, 1, NOW - 30 * S, &[]);
    let b = lined(&bob, 2, NOW - 20 * S, 0, Some(id(&a)), &[id(&a)]);
    let c = line(&alice, 3, NOW - 10 * S, &[id(&b)]);
    // In another order than their own; the oldest as history.
    assert_eq!(
        [
            device.line(&c, &by_alice, Live, NOW),
            device.line(&a, &by_alice, History, NOW),
            device.line(&b, &by_bob, Live, NOW)
        ],
        [(KEPT, true), (KEPT, false), (KEPT, true)]
    );
    let read = |of: &RoomLine, text: &'static str| Shown {
        id: id(of),
        author: of.line.author,
        at_ms: of.line.at_ms,
        text,
        reply_to: of.line.reply_to,
        gap: false,
    };
    assert_eq!(
        device.room.lines(NOW),
        [read(&a, "1"), read(&b, "2"), read(&c, "3")]
    );
    // Again, forged, and a stranger's: what the judge drops is not passed on, however it came.
    let mut forged = line(&alice, 4, NOW, &[]);
    forged.line.text.push('!');
    let mut stranger = by_bob;
    stranger.standing.member = false;
    assert_eq!(
        [
            device.line(&c, &by_alice, Live, NOW),
            device.line(&forged, &by_alice, Live, NOW),
            device.line(&line(&bob, 5, NOW, &[]), &stranger, Live, NOW)
        ],
        [
            dropped(Dropped::Seen),
            dropped(Dropped::Unsigned(ClearError::BadSignature)),
            dropped(Dropped::NotMember)
        ]
    );
}

#[test]
fn over_its_bound_the_oldest_slot_leaves_and_nothing_as_old_is_taken_again() {
    let alice = who(1);
    let by = reads(&alice, 0);
    let mut device = Device::new(3, false);
    let l = |n: u16| line(&alice, n, THEN + n as u64 * S, &[]);
    // Not yet over: nothing left, and more may lie before.
    for n in [20, 40, 30] {
        device.line(&l(n), &by, History, NOW);
    }
    assert_eq!(
        (
            device.shown(NOW),
            device.head().edge,
            device.room.earlier(3, NOW, WAIT)
        ),
        (vec![20, 30, 40], None, Earlier::More)
    );
    // One more: the oldest leaves, the edge is where it stood, and this device keeps no more.
    assert_eq!(device.line(&l(50), &by, History, NOW), (KEPT, false));
    assert_eq!(
        (
            device.shown(NOW),
            device.head().edge,
            device.room.earlier(3, NOW, WAIT)
        ),
        (vec![30, 40, 50], Some(key(&l(20))), Earlier::NotKept)
    );
    // Under the edge, and above it but older than all a full value holds: not taken.
    assert_eq!(
        [
            device.line(&l(10), &by, History, NOW),
            device.line(&l(25), &by, History, NOW)
        ],
        [left(Why::BeyondKept); 2]
    );
    // The second was dropped for the bound as it came: the edge is where it would have stood.
    assert_eq!(
        (device.shown(NOW), device.head().edge),
        (vec![30, 40, 50], Some(key(&l(25))))
    );
}

#[test]
fn a_line_taken_back_loses_its_text_at_once_and_keeps_its_slot_until_it_is_the_oldest() {
    let (alice, bob) = (who(1), who(2));
    let by = reads(&alice, 0);
    let mut device = Device::new(4, false);
    let l = |n: u16| line(&alice, n, THEN + n as u64 * S, &[]);
    for n in [10, 20, 30] {
        device.line(&l(n), &by, History, NOW);
    }
    // Bob may not take back alice's line; she may, and the note that came live is passed on.
    let gone = own_delete(&alice, NOW, &l(20));
    assert_eq!(
        [
            device.note(&own_delete(&bob, NOW, &l(20)), &reads(&bob, 0), Live, NOW),
            device.note(&gone, &by, Live, NOW)
        ],
        [dropped(Dropped::NoRight), (KEPT, true)]
    );
    // The text is in the value and in its rows no more: the slot holds the note in the line's place.
    assert_eq!(
        (
            device.shown(NOW),
            device.kinds().as_str(),
            device.store[&2].what.clone()
        ),
        (
            vec![10, 30],
            "head line gone line",
            RoomRowWhat::Gone(RoomGone {
                key: key(&l(20)),
                note_id: note_id(&gone),
                note: gone.clone()
            })
        )
    );
    // The line comes again: not taken. The note again: seen.
    assert_eq!(
        [
            device.line(&l(20), &by, History, NOW),
            device.note(&gone, &by, Live, NOW)
        ],
        [left(Why::TakenBack), dropped(Dropped::Seen)]
    );
    // ITS SLOT IS ONE OF THE FOUR: two more lines, and line 10 leaves; a third, and the slot leaves, as the oldest.
    for n in [40, 50, 60] {
        device.line(&l(n), &by, History, NOW);
    }
    assert_eq!(
        (device.shown(NOW), device.head().edge),
        (vec![30, 40, 50, 60], Some(key(&l(20))))
    );
}

#[test]
fn a_delete_that_comes_before_its_line_holds_it_out_and_one_dated_before_its_line_does_nothing() {
    let alice = who(1);
    let by = reads(&alice, 0);
    let mut device = Device::new(4, false);
    let x = line(&alice, 1, NOW - 20 * S, &[]);
    let y = line(&alice, 2, NOW - 10 * S, &[]);
    // x: its delete is dated after it and comes first, live. It is believed and passed on, the line is not taken
    // when it comes, and a page reads nothing of either.
    let of_x = own_delete(&alice, NOW - 15 * S, &x);
    assert_eq!(
        [
            device.note(&of_x, &by, Live, NOW),
            device.line(&x, &by, Live, NOW),
            device.note(&of_x, &by, Live, NOW)
        ],
        [(KEPT, true), left(Why::TakenBack), dropped(Dropped::Seen)]
    );
    assert_eq!(
        (device.shown(NOW), device.kinds().as_str()),
        (vec![], "head mark")
    );
    // y: its delete is dated BEFORE it. It comes first and is believed, as nobody can know better yet. Then the
    // line comes and is kept, and the mark goes. The note again: it is before its line.
    let of_y = own_delete(&alice, NOW - 15 * S, &y);
    assert_eq!(
        [
            device.note(&of_y, &by, Live, NOW).0,
            device.line(&y, &by, Live, NOW).0,
            device.note(&of_y, &by, Live, NOW).0
        ],
        [KEPT, KEPT, Outcome::Left(Why::BeforeItsLine)]
    );
    assert_eq!(
        (device.shown(NOW), device.kinds().as_str()),
        (vec![2], "head mark line")
    );
}

#[test]
fn of_two_deletes_of_one_line_the_newer_note_holds_in_whatever_order_they_came() {
    let (alice, carol, dave) = (who(1), who(3), who(4));
    let l = line(&alice, 1, THEN, &[]);
    let early = delete(&carol, THEN + 10 * S, id(&l));
    let late = delete(&carol, THEN + 20 * S, id(&l));
    // Two of one time: the larger id of the note is the newer.
    let one = delete(&carol, THEN + 30 * S, id(&l));
    let other = delete(&dave, THEN + 30 * S, id(&l));
    let (smaller, larger) = if note_id(&one) < note_id(&other) {
        (one, other)
    } else {
        (other, one)
    };
    // What became of two notes, and the note a device holds after them: with the line held (a Gone slot), and
    // never held (a mark).
    let holds = |held: bool, notes: [&RoomNote; 2]| {
        let mut device = Device::new(4, false);
        if held {
            device.line(&l, &reads(&alice, 0), History, NOW);
        }
        let took = notes.map(|note| {
            let by = if note.note.author == carol.account {
                &carol
            } else {
                &dave
            };
            device.note(note, &reads(by, RIGHT_DELETE), History, NOW).0
        });
        let holding = device.stored().into_iter().find_map(|row| match row.what {
            RoomRowWhat::Gone(gone) | RoomRowWhat::Mark(gone) => Some(gone.note_id),
            _ => None,
        });
        (took, holding)
    };
    let older = Outcome::Left(Why::Older);
    for held in [true, false] {
        assert_eq!(
            [holds(held, [&early, &late]), holds(held, [&late, &early])],
            [
                ([KEPT, KEPT], Some(note_id(&late))),
                ([KEPT, older], Some(note_id(&late)))
            ],
            "the line was held: {held}"
        );
        assert_eq!(
            [
                holds(held, [&smaller, &larger]),
                holds(held, [&larger, &smaller])
            ],
            [
                ([KEPT, KEPT], Some(note_id(&larger))),
                ([KEPT, older], Some(note_id(&larger)))
            ],
            "the line was held: {held}"
        );
    }
}

#[test]
fn a_delete_that_names_a_note_takes_back_nothing() {
    let (alice, carol) = (who(1), who(3));
    let admin = reads(&carol, RIGHT_DELETE | RIGHT_PIN);
    let mut device = Device::new(4, false);
    let l = |n: u16| line(&alice, n, THEN + n as u64 * S, &[]);
    for n in [10, 20] {
        device.line(&l(n), &reads(&alice, 0), History, NOW);
    }
    // The three kinds of note a value holds: the pin note, the note of a Gone slot, the note of a mark.
    let held = [
        pin(&carol, THEN + 30 * S, Some(id(&l(10)))),
        delete(&carol, THEN + 30 * S, id(&l(20))),
        delete(&carol, THEN + 30 * S, [7; 16]),
    ];
    for note in &held {
        device.note(note, &admin, History, NOW);
    }
    assert_eq!(
        [&held[0], &held[1], &held[2]].map(|note| device.note(
            &delete(&carol, NOW, note_id(note)),
            &admin,
            Live,
            NOW
        )),
        [left(Why::NotALine); 3]
    );
}

#[test]
fn a_member_at_full_rate_sending_only_deletes_of_ids_nobody_holds_pushes_out_no_line() {
    let (alice, mallory) = (who(1), who(5));
    let mut device = Device::new(4, true);
    for n in [10, 20, 30, 40] {
        let l = line(&alice, n, THEN + n as u64 * S, &[]);
        device.line(&l, &reads(&alice, 0), History, NOW);
    }
    let before = (device.shown(NOW), device.room.earlier(3, NOW, WAIT));
    // Two a second for 150 seconds, each of a line that the member "wrote": 32 bytes of its choosing give an id.
    let mut now = NOW;
    for n in 0..300u32 {
        now += S / 2;
        let mut signed = [0; 32];
        signed[..4].copy_from_slice(&n.to_le_bytes());
        let what = RoomDelete {
            id: room_line_id_of(mallory.account, &signed),
            signed: Some(signed),
        };
        let delete = note(&mallory, now, RoomNoteWhat::Delete(what));
        device.note(&delete, &reads(&mallory, 0), Live, now);
    }
    // A page reads what it read; and of all those deletes the value knows as many as it keeps of anything.
    assert_eq!(
        (device.shown(now), device.room.earlier(3, now, WAIT)),
        before
    );
    assert_eq!((device.count("mark"), device.count("line")), (4, 4));
}

#[test]
fn the_pinned_line_is_never_the_slot_that_leaves_and_leaves_when_the_pin_moves_on() {
    let (alice, carol) = (who(1), who(3));
    let by = reads(&alice, 0);
    let admin = reads(&carol, RIGHT_PIN);
    let mut device = Device::new(3, false);
    let l = |n: u16| line(&alice, n, THEN + n as u64 * S, &[]);
    let pin_at = |at: u64, n: Option<u16>| pin(&carol, THEN + at * S, n.map(|n| id(&l(n))));
    for n in [10, 20, 30] {
        device.line(&l(n), &by, History, NOW);
    }
    // Nothing is pinned; then line 10 is.
    assert_eq!(
        (
            device.pinned(NOW),
            device.note(&pin_at(100, Some(10)), &admin, History, NOW),
            device.pinned(NOW)
        ),
        (None, (KEPT, false), Some((id(&l(10)), Some(10))))
    );
    // Two more lines: 20 and 30 leave for the bound, the pinned line stays.
    for n in [40, 50] {
        device.line(&l(n), &by, History, NOW);
    }
    assert_eq!(
        (device.shown(NOW), device.head().edge),
        (vec![10, 40, 50], Some(key(&l(30))))
    );
    // An older pin note changes nothing, and the one that holds is seen.
    assert_eq!(
        [
            device.note(&pin_at(99, Some(40)), &admin, History, NOW),
            device.note(&pin_at(100, Some(10)), &admin, History, NOW)
        ],
        [left(Why::Older), dropped(Dropped::Seen)]
    );
    // THE PIN MOVES ON: line 10 stood under the edge for the pin alone, and leaves at once.
    device.note(&pin_at(110, Some(50)), &admin, History, NOW);
    assert_eq!(
        (device.shown(NOW), device.pinned(NOW)),
        (vec![40, 50], Some((id(&l(50)), Some(50))))
    );
    // There is room now, and still nothing at or under the edge is taken: line 30 stood AT it. Not for a pin
    // either: of a pin that names line 20 a page reads the id and no line.
    device.note(&pin_at(120, Some(20)), &admin, History, NOW);
    assert_eq!(
        (
            [30, 10, 20].map(|n| device.line(&l(n), &by, History, NOW)),
            device.pinned(NOW)
        ),
        ([left(Why::BeyondKept); 3], Some((id(&l(20)), None)))
    );
    // A pinned line above the edge is taken though it is older than all a full value holds, and another leaves.
    device.line(&l(60), &by, History, NOW);
    device.note(&pin_at(130, Some(35)), &admin, History, NOW);
    assert_eq!(
        (device.line(&l(35), &by, History, NOW), device.shown(NOW)),
        ((KEPT, false), vec![35, 50, 60])
    );
    device.line(&l(70), &by, History, NOW);
    let before = device.shown(NOW);
    // NOTHING IS PINNED, says a newer note: line 35 is under the edge by now, and leaves.
    device.note(&pin_at(140, None), &admin, History, NOW);
    assert_eq!(
        (before, device.pinned(NOW), device.shown(NOW)),
        (vec![35, 60, 70], None, vec![60, 70])
    );
}

#[test]
fn a_row_that_one_call_changes_and_then_drops_is_only_dropped() {
    let (alice, carol) = (who(1), who(3));
    let by = reads(&alice, 0);
    let admin = reads(&carol, RIGHT_PIN);
    let mut device = Device::new(2, false);
    // Line 1 is over five seconds from NOW. It is pinned, so it stays when newer lines fill the value: under
    // the edge, in row 1.
    let first = lined(&alice, 1, NOW, 5, None, &[]);
    device.line(&first, &by, History, NOW);
    device.note(&pin(&carol, NOW, Some(id(&first))), &admin, History, NOW);
    for n in [2, 3] {
        let at = NOW + n as u64 * S;
        device.line(&line(&alice, n, at, &[]), &by, History, at);
    }
    // Its end has come when a note says that nothing is pinned: the call makes the slot bare, and then the slot
    // leaves, for it stood there for the pin alone. Of that row the store is told one thing: drop it.
    let nothing = pin(&carol, NOW + 4 * S, None);
    let took = device
        .room
        .take_note(&nothing, &admin, History, NOW + 5 * S);
    let put: Vec<u32> = took.writes.put.iter().map(|row| row.n).collect();
    assert_eq!((took.what, put, took.writes.drop), (KEPT, vec![0], vec![1]));
}

#[test]
fn a_line_whose_end_has_come_is_read_no_more_and_its_slot_stays_bare() {
    let (alice, carol) = (who(1), who(3));
    let by = reads(&alice, 0);
    let admin = reads(&carol, RIGHT_DELETE | RIGHT_PIN);
    let mut device = Device::new(4, true);
    // x ends 5 seconds after it was written, by its writer's wish. y names it. x is the pinned line.
    let x = lined(&alice, 1, NOW, 5, None, &[]);
    let y = line(&alice, 2, NOW + S, &[id(&x)]);
    let end = NOW + 5 * S;
    device.line(&x, &by, Live, NOW);
    device.line(&y, &by, Live, NOW + S);
    device.note(&pin(&carol, NOW + S, Some(id(&x))), &admin, Live, NOW + S);
    // Read a millisecond before its end, and at it: no call changed the value between the two.
    let read = |device: &Device, now: u64| (device.shown(now), device.pinned(now));
    assert_eq!(
        [read(&device, end - 1), read(&device, end)],
        [
            (vec![1, 2], Some((id(&x), Some(1)))),
            (vec![2], Some((id(&x), None)))
        ]
    );
    // The next call that hands in a time turns the slot: one row, with the line's place and nothing of its text.
    let writes = device.room.at(end);
    assert_eq!(
        writes,
        Writes {
            put: vec![RoomRow {
                room: lobby().clone(),
                n: 1,
                what: RoomRowWhat::Ended(key(&x))
            }],
            drop: vec![]
        }
    );
    device.write(writes);
    // ITS ID STAYS KNOWN. The line is not taken again; y, which names it, misses nothing (this device made the
    // room, so the room starts here); and a delete of it changes nothing.
    assert_eq!(
        (
            device.line(&x, &by, History, end),
            device.room.earlier(0, end, WAIT),
            device.note(&delete(&carol, end, id(&x)), &admin, Live, end)
        ),
        (dropped(Dropped::Seen), Earlier::Start, left(Why::LineEnded))
    );
    // A DEVICE THAT NEVER HELD IT (a limit): the judge drops the ended line there, and its id stays missing.
    let mut late = Device::new(4, true);
    assert_eq!(
        (
            late.line(&y, &by, History, end),
            late.line(&x, &by, History, end),
            late.room.earlier(0, end, WAIT)
        ),
        ((KEPT, false), dropped(Dropped::Ended), Earlier::None)
    );
    // The room's timer ends a line as its writer's wish does: as the caller read it when the line was taken.
    let z = line(&alice, 3, NOW + 2 * S, &[]);
    let timed = Writer { timer: 5, ..by };
    late.line(&z, &timed, History, end);
    assert_eq!(
        [late.shown(NOW + 7 * S - 1), late.shown(NOW + 7 * S)],
        [vec![2, 3], vec![2]]
    );
}

#[test]
fn a_line_says_that_something_before_it_is_missing_where_the_gap_is() {
    let (alice, carol) = (who(1), who(3));
    let by = reads(&alice, 0);
    // The lines of this test by their numbers; each names the lines given, as they are made here.
    let mut made: BTreeMap<u16, RoomLine> = BTreeMap::new();
    for (n, after) in [
        (10, vec![]),
        (20, vec![]),
        (30, vec![20]),
        (40, vec![20, 30]),
        (110, vec![]),
        (120, vec![]),
        (130, vec![]),
        (140, vec![]),
        (150, vec![140, 130]),
        (160, vec![150, 140]),
        (165, vec![]),
        (170, vec![160, 165]),
    ] {
        let named: Vec<Id> = after.iter().map(|n: &u16| id(&made[n])).collect();
        made.insert(n, line(&alice, n, THEN + n as u64 * S, &named));
    }
    // What a page reads after these lines came and then a delete of the line `gone` (held or not): the lines
    // with their mark, and what lies before the oldest on a device that made the room.
    let read = |keep: u32, lines: &[u16], gone: Option<u16>| {
        let mut device = Device::new(keep, true);
        for n in lines {
            device.line(&made[n], &by, History, NOW);
        }
        if let Some(n) = gone {
            let note = delete(&carol, NOW, id(&made[&n]));
            device.note(&note, &reads(&carol, RIGHT_DELETE), History, NOW);
        }
        let gaps: Vec<(u16, bool)> = device
            .room
            .lines(NOW)
            .iter()
            .map(|line| (line.text.parse().unwrap(), line.gap))
            .collect();
        (gaps, device.room.earlier(0, NOW, WAIT))
    };
    // 30 and 40 name 20, which is not held: the gap is before 30, the lower of the two.
    assert_eq!(
        read(8, &[10, 30, 40], None),
        (vec![(10, false), (30, true), (40, false)], Earlier::None)
    );
    // 20 came, or is known as taken back (a mark): nothing is missing, and the room starts at its first line.
    assert_eq!(
        [
            read(8, &[10, 20, 30, 40], None),
            read(8, &[10, 30, 40], Some(20))
        ],
        [
            (
                vec![(10, false), (20, false), (30, false), (40, false)],
                Earlier::Start
            ),
            (vec![(10, false), (30, false), (40, false)], Earlier::Start)
        ]
    );
    // No slot is below 30: what lies before the lowest slot is not a gap among the lines. It is what `earlier`
    // says, and that is never Start while a named message is missing.
    assert_eq!(
        read(8, &[30, 40], None),
        (vec![(30, false), (40, false)], Earlier::None)
    );
    // THE BOUND DROPPED 110, 120 AND 130 (keep is 4), and 140 was taken back. 150 names 130, which the value
    // knows no more: no gap is said for it, nor for any line up to the first that names only what is known
    // (160). Above that a gap is a gap: 170 names 165.
    assert_eq!(
        read(4, &[110, 120, 130, 140, 150, 160, 170], Some(140)),
        (
            vec![(150, false), (160, false), (170, true)],
            Earlier::NotKept
        )
    );
}

#[test]
fn marks_are_bounded_as_slots_are_and_none_stands_at_or_under_the_edge() {
    let (alice, carol) = (who(1), who(3));
    let admin = reads(&carol, RIGHT_DELETE);
    let mut device = Device::new(2, false);
    // A delete of a line that is not held, dated `at` seconds in: the line's id is its date.
    let gone = |at: u8| delete(&carol, THEN + at as u64 * S, [at; 16]);
    let marks = |device: &Device| -> Vec<Id> {
        let of = |row: RoomRow| match row.what {
            RoomRowWhat::Mark(mark) => Some(mark.key.id),
            _ => None,
        };
        device.stored().into_iter().filter_map(of).collect()
    };
    for at in [10, 20] {
        device.note(&gone(at), &admin, History, NOW);
    }
    // The set is full. One older than both is not kept; one between them is, and the oldest leaves for it.
    assert_eq!(
        (
            device.note(&gone(5), &admin, History, NOW),
            device.note(&gone(15), &admin, History, NOW),
            marks(&device)
        ),
        (
            left(Why::BeyondKept),
            (KEPT, false),
            vec![[15; 16], [20; 16]]
        )
    );
    // THE EDGE RISES past them (three lines into two slots): they leave.
    for n in [30, 40, 50] {
        let l = line(&alice, n, THEN + n as u64 * S, &[]);
        device.line(&l, &reads(&alice, 0), History, NOW);
    }
    assert_eq!(
        (device.head().edge.map(|edge| edge.at_ms), marks(&device)),
        (Some(THEN + 30 * S), vec![])
    );
    // And a delete dated under the edge leaves no mark; one dated above it does.
    assert_eq!(
        (
            device.note(&gone(25), &admin, History, NOW),
            device.note(&gone(35), &admin, History, NOW),
            marks(&device)
        ),
        (left(Why::BeyondKept), (KEPT, false), vec![[35; 16]])
    );
}

#[test]
fn two_values_that_took_the_same_lines_and_notes_in_any_order_show_a_page_the_same() {
    let (alice, bob, carol) = (who(1), who(2), who(3));
    let at = |n: u64| THEN + n * S;
    let a: Vec<RoomLine> = [10, 20, 30, 40]
        .map(|n| line(&alice, n, at(n as u64), &[]))
        .to_vec();
    let b = [
        line(&bob, 15, at(15), &[id(&a[0])]),
        line(&bob, 25, at(25), &[id(&a[1]), id(&a[0])]),
        line(&bob, 35, at(35), &[[9; 16]]),
    ];
    enum Item {
        Line(RoomLine),
        Note(RoomNote),
    }
    let mut items: Vec<Item> = a.iter().chain(&b).cloned().map(Item::Line).collect();
    items.extend(
        [
            // Alice takes back 20, by a note dated after it; and 30, by a note dated BEFORE it, which does nothing.
            own_delete(&alice, at(50), &a[1]),
            own_delete(&alice, at(29), &a[2]),
            // Carol takes back 15 twice, and an id that nobody holds.
            delete(&carol, at(60), id(&b[0])),
            delete(&carol, at(70), id(&b[0])),
            delete(&carol, at(60), [8; 16]),
            // Three pin notes: the newest names 25.
            pin(&carol, at(80), Some(id(&a[0]))),
            pin(&carol, at(90), Some(id(&b[1]))),
            pin(&carol, at(85), Some(id(&a[3]))),
        ]
        .map(Item::Note),
    );
    let page = |order: &[usize]| {
        let mut device = Device::new(64, false);
        for at in order {
            match &items[*at] {
                Item::Line(line) => {
                    let by = if line.line.author == alice.account {
                        &alice
                    } else {
                        &bob
                    };
                    device.line(line, &reads(by, 0), History, NOW)
                }
                Item::Note(note) => {
                    let by = if note.note.author == alice.account {
                        reads(&alice, 0)
                    } else {
                        reads(&carol, RIGHT_DELETE | RIGHT_PIN)
                    };
                    device.note(note, &by, History, NOW)
                }
            };
        }
        let lines: Vec<(u16, bool)> = device
            .room
            .lines(NOW)
            .iter()
            .map(|line| (line.text.parse().unwrap(), line.gap))
            .collect();
        (lines, device.pinned(NOW))
    };
    // As they are listed: the lines before the notes on them.
    let mut order: Vec<usize> = (0..items.len()).collect();
    let listed = page(&order);
    assert_eq!(
        listed,
        (
            vec![
                (10, false),
                (25, false),
                (30, false),
                (35, true),
                (40, false)
            ],
            Some((id(&b[1]), Some(25)))
        )
    );
    // And in fifty other orders.
    let mut draw = Draw(0x9e37_79b9_7f4a_7c15);
    for _ in 0..50 {
        for at in (1..order.len()).rev() {
            order.swap(at, draw.below(at + 1));
        }
        assert_eq!(page(&order), listed, "{order:?}");
    }
}

#[test]
fn a_line_that_was_held_and_taken_back_never_returns_whatever_comes_after() {
    let (alice, carol) = (who(1), who(3));
    let by = reads(&alice, 0);
    let admin = reads(&carol, RIGHT_DELETE | RIGHT_PIN);
    let l = |n: u16| line(&alice, n, THEN + n as u64 * S, &[]);
    let gone = own_delete(&alice, THEN + 500 * S, &l(100));
    for seed in 1..=40u64 {
        let mut draw = Draw(seed);
        let mut device = Device::new(3, false);
        // Line 100 is held. Then, in a drawn order: its delete; the line again; newer lines, which push the oldest
        // out; older lines; pin notes that name it, another line, or nothing.
        device.line(&l(100), &by, History, NOW);
        let (mut taken_back, mut newest, mut pins) = (false, 100, 0);
        for step in 0..80 {
            match draw.below(8) {
                0 => {
                    device.note(&gone, &by, History, NOW);
                    taken_back = true;
                }
                1 | 2 => {
                    device.line(&l(100), &by, History, NOW);
                }
                3 => {
                    newest += 1;
                    device.line(&l(newest), &by, History, NOW);
                }
                4 => {
                    let older = 50 + draw.below(60) as u16;
                    device.line(&l(older), &by, History, NOW);
                }
                at => {
                    pins += 1;
                    let named = [Some(l(100)), Some(l(newest)), None][at - 5..][0]
                        .as_ref()
                        .map(id);
                    let note = pin(&carol, THEN + (600 + pins) * S, named);
                    device.note(&note, &admin, History, NOW);
                }
            }
            assert!(
                !(taken_back && device.shown(NOW).contains(&100)),
                "seed {seed}, step {step}"
            );
        }
    }
}

#[test]
fn the_value_made_again_from_the_rows_written_is_the_value() {
    let people = [who(1), who(2), who(3)];
    let writers = [
        reads(&people[0], 0),
        reads(&people[1], 0),
        reads(&people[2], RIGHT_DELETE | RIGHT_PIN),
    ];
    // Rows of another room in the same store.
    let mut other = Device::of(named("other"), 4, false);
    let elsewhere = make_room_line(
        &people[0].id,
        named("other"),
        [1; 16],
        people[0].account,
        1,
        THEN,
        0,
        "elsewhere",
        None,
        &[],
    )
    .unwrap();
    other.line(&elsewhere, &writers[0], History, NOW);
    assert_eq!(other.kinds(), "head line");
    assert!(HeldRoom::from_rows(lobby(), other.stored()).is_none());
    let keep = 4;
    for seed in 1..=12u64 {
        let mut draw = Draw(seed);
        let mut device = Device::new(keep, seed % 2 == 0);
        let mut now = NOW;
        let mut lines: Vec<(usize, RoomLine)> = vec![];
        let mut notes: Vec<(usize, RoomNote)> = vec![];
        for step in 0..150u16 {
            now += 400 * draw.below(4) as u64;
            let who = draw.below(3);
            let how = [Live, History][draw.below(2)];
            match draw.below(10) {
                // A new line: dated now or a little before, some with an end of their own, naming lines made before.
                0..=3 => {
                    let after: Vec<Id> = lines
                        .iter()
                        .rev()
                        .take(draw.below(3))
                        .map(|(_, line)| id(line))
                        .collect();
                    let expire = [0, 0, 0, 2][draw.below(4)];
                    let at_ms = now - S * draw.below(3) as u64;
                    let line = lined(&people[who], 1000 + step, at_ms, expire, None, &after);
                    device.line(&line, &writers[who], how, now);
                    lines.push((who, line));
                }
                // A line again.
                4 if !lines.is_empty() => {
                    let (who, line) = &lines[draw.below(lines.len())];
                    device.line(line, &writers[*who], History, now);
                }
                // Its own author takes a line back: by a note dated now, or dated before the line.
                5 if !lines.is_empty() => {
                    let (who, line) = &lines[draw.below(lines.len())];
                    let at_ms = [now, line.line.at_ms - 1][draw.below(2)];
                    let note = own_delete(&people[*who], at_ms, line);
                    device.note(&note, &writers[*who], how, now);
                    notes.push((*who, note));
                }
                // The administrator takes back a line, or an id nobody holds.
                6 => {
                    let named = match draw.below(3) {
                        0 => [step as u8; 16],
                        _ if lines.is_empty() => [0; 16],
                        _ => id(&lines[draw.below(lines.len())].1),
                    };
                    let note = delete(&people[2], now, named);
                    device.note(&note, &writers[2], how, now);
                    notes.push((2, note));
                }
                // A pin: a line, or nothing.
                7 => {
                    let named = match draw.below(4) {
                        0 => None,
                        _ if lines.is_empty() => None,
                        _ => Some(id(&lines[draw.below(lines.len())].1)),
                    };
                    let note = pin(&people[2], now, named);
                    device.note(&note, &writers[2], how, now);
                    notes.push((2, note));
                }
                // A note again.
                8 if !notes.is_empty() => {
                    let (who, note) = &notes[draw.below(notes.len())];
                    device.note(note, &writers[*who], History, now);
                }
                // Only the time.
                _ => {
                    let writes = device.room.at(now);
                    device.write(writes);
                }
            }
            // WHAT WAS WRITTEN is every row of the value, call after call.
            assert_eq!(
                device.stored(),
                device.room.rows(),
                "seed {seed}, step {step}"
            );
            // EVERY BOUND HOLDS, whatever came: slots, marks, and the numbers the rows have.
            let slots = device.count("line") + device.count("gone") + device.count("ended");
            let highest = *device.store.keys().last().unwrap();
            assert!(
                slots <= keep as usize
                    && device.count("mark") <= keep as usize
                    && highest <= 2 * keep,
                "seed {seed}, step {step}: {}",
                device.kinds()
            );
            // The head says the highest number in use: a room is read alone by its numbers.
            assert_eq!(device.head().top, highest, "seed {seed}, step {step}");
            if step % 10 != 9 {
                continue;
            }
            // THE VALUE FROM ITS ROWS, read out of a store that holds another room's rows too.
            let rows = device.stored().into_iter().chain(other.stored());
            let again = HeldRoom::from_rows(lobby(), rows).unwrap();
            assert_eq!(again.rows(), device.room.rows(), "seed {seed}, step {step}");
            // IT READS THE SAME, and it takes what comes next the same: every line and every note there was,
            // again; a new line; and the time ten seconds on.
            let read = |room: &HeldRoom| {
                let pinned = room.pin(now).map(|(id, line)| (id, line.is_some()));
                let lines: Vec<(Id, bool)> =
                    room.lines(now).iter().map(|l| (l.id, l.gap)).collect();
                (lines, pinned, room.earlier(2, now, WAIT))
            };
            let next = |room: &HeldRoom| {
                let fresh = line(&people[0], 5000 + step, now - 1, &[]);
                let mut took = vec![room.clone().take_line(&fresh, &writers[0], History, now)];
                for (who, line) in &lines {
                    took.push(room.clone().take_line(line, &writers[*who], History, now));
                }
                for (who, note) in &notes {
                    took.push(room.clone().take_note(note, &writers[*who], History, now));
                }
                (took, room.clone().at(now + 10 * S))
            };
            assert_eq!(read(&again), read(&device.room), "seed {seed}, step {step}");
            assert_eq!(next(&again), next(&device.room), "seed {seed}, step {step}");
        }
    }
}

#[test]
fn a_rate_is_kept_for_4096_writers_at_once_and_history_takes_no_place_there() {
    let by_seed = |n: u16| {
        let mut seed = [0xa5; 32];
        seed[..2].copy_from_slice(&n.to_le_bytes());
        Who {
            account: 100_000 + n as u64,
            version: 1,
            id: Identity::from_seed(&seed, CHAIN),
        }
    };
    // (It keeps every line of this test: nothing here is dropped for the bound.)
    let many: u16 = 4096;
    let mut device = Device::new(3 * many as u32, false);
    // HISTORY HAS NO RATE and takes no place: a line each of 4096 writers, and one more writes live.
    let mut took = vec![];
    for n in 1..=many {
        let who = by_seed(n);
        took.push(device.line(&line(&who, n, NOW - S, &[]), &reads(&who, 0), History, NOW));
    }
    let places = device.room.on_account();
    let last = by_seed(many + 1);
    took.push(device.line(&line(&last, 1, NOW, &[]), &reads(&last, 0), Live, NOW));
    assert!(
        took.iter().rev().skip(1).all(|took| *took == (KEPT, false))
            && took[many as usize] == (KEPT, true),
        "{:?}",
        took.iter().position(|took| took.0 != KEPT)
    );
    assert_eq!((places, device.room.on_account()), (0, 1));
    // LIVE: 4095 more writers are on account with that one, and the next finds no place: its line and its note
    // are not taken and not passed on. As history its line is taken.
    for n in 1..many {
        let who = by_seed(n);
        device.line(&line(&who, 9000, NOW, &[]), &reads(&who, 0), Live, NOW);
    }
    let late = by_seed(many);
    let by = reads(&late, 0);
    let (x, y) = (line(&late, 9001, NOW, &[]), line(&late, 9002, NOW, &[]));
    let full = [
        device.line(&x, &by, Live, NOW),
        device.note(&own_delete(&late, NOW, &y), &by, Live, NOW),
        device.line(&x, &by, History, NOW),
    ];
    // THE BOUND: 4096 writers are on account, and the history line took no place there.
    let places = device.room.on_account();
    assert_eq!(
        (
            full,
            places,
            // A writer that is on account is held to its rate and to nothing more.
            device.line(&line(&last, 2, NOW, &[]), &reads(&last, 0), Live, NOW),
            // A second later the others' time has come, and there is a place.
            device.line(&y, &by, Live, NOW + S)
        ),
        (
            [left(Why::Busy), left(Why::Busy), (KEPT, false)],
            4096,
            (KEPT, true),
            (KEPT, true)
        )
    );
}

#[test]
fn a_writer_is_charged_only_for_what_is_passed_on() {
    // Alice has a burst of ten. Nine lines; then five times a line that an administrator took back before it
    // came, which is not taken and costs her nothing; so a tenth line goes, and an eleventh does not.
    let (alice, carol) = (who(1), who(3));
    let by = reads(&alice, 0);
    let mut device = Device::new(16, false);
    let back = line(&alice, 100, NOW, &[]);
    device.note(
        &delete(&carol, NOW, id(&back)),
        &reads(&carol, RIGHT_DELETE),
        History,
        NOW,
    );
    let mut took = vec![];
    for n in 1..=9 {
        took.push(device.line(&line(&alice, n, NOW, &[]), &by, Live, NOW));
    }
    for _ in 0..5 {
        took.push(device.line(&back, &by, Live, NOW));
    }
    for n in 10..=11 {
        took.push(device.line(&line(&alice, n, NOW, &[]), &by, Live, NOW));
    }
    let mut expected = vec![(KEPT, true); 9];
    expected.extend([left(Why::TakenBack); 5]);
    expected.extend([(KEPT, true), dropped(Dropped::TooFast)]);
    assert_eq!(took, expected);
}

#[test]
fn a_value_keeps_as_many_slots_as_it_was_made_for_and_never_fewer_than_two() {
    let alice = who(1);
    let by = reads(&alice, 0);
    let held = |keep: u32, lines: u16| {
        let mut device = Device::new(keep, false);
        for n in 1..=lines {
            device.line(&line(&alice, n, THEN + n as u64, &[]), &by, History, NOW);
        }
        device.shown(NOW).len()
    };
    assert_eq!(
        [held(ROOM_KEEP, 2001), held(1, 3), held(0, 3)],
        [2000, 2, 2]
    );
    // The largest line there is, as the row it is kept in.
    let room = named(&"r".repeat(MAX_ROOM_NAME));
    let largest = make_room_line(
        &alice.id,
        room,
        [0xff; 16],
        alice.account,
        alice.version,
        THEN,
        u32::MAX,
        &"x".repeat(MAX_ROOM_TEXT),
        Some([9; 16]),
        &[[8; 16]; MAX_ROOM_AFTER],
    )
    .unwrap();
    let mut device = Device::of(room, 2, false);
    assert_eq!(device.line(&largest, &by, History, NOW), (KEPT, false));
    let row = &device.store[&1];
    assert_eq!(unpack::<RoomRow>(&pack(row).unwrap()).as_ref(), Ok(row));
    println!(
        "SIZE the largest row of a held room: {} bytes",
        pack(row).unwrap().len()
    );
}

// ------------------------------- asking, answering, and an answer taken

/// What the caller reads of the people of these tests, whenever it is asked: who(3) administers.
fn everyone(author: Account, _version: u32, _at_ms: u64) -> Option<Writer> {
    let n = (author - 1000) as u8;
    let rights = if n == 3 { RIGHT_DELETE | RIGHT_PIN } else { 0 };
    Some(reads(&who(n), rights))
}

/// An answer with nothing in it.
fn nothing(start: bool) -> RoomAnswer {
    RoomAnswer {
        room: lobby().clone(),
        notes: vec![],
        lines: vec![],
        whole: true,
        start,
    }
}

fn asks(wanted: &[Id], range: Option<(Option<RoomKey>, RoomKey)>, most: u32) -> RoomAsk {
    RoomAsk {
        room: lobby().clone(),
        wanted: wanted.to_vec(),
        range: range.map(|(after, before)| RoomRange { after, before }),
        most,
    }
}

/// The range that is everything, as it is on the wire.
const ALL: (Option<RoomKey>, RoomKey) = (
    None,
    RoomKey {
        at_ms: u64::MAX,
        id: [0xff; 16],
    },
);

/// The lines 1 to `n` of alice, a second apart, each naming the one before it; and `also`: (a line, one more
/// line it names).
fn chain(n: u16, also: &[(u16, u16)]) -> BTreeMap<u16, RoomLine> {
    let alice = who(1);
    let mut made: BTreeMap<u16, RoomLine> = BTreeMap::new();
    for k in 1..=n {
        let mut after: Vec<Id> = made.get(&(k - 1)).map(id).into_iter().collect();
        let more = also.iter().filter(|(line, _)| *line == k);
        after.extend(more.map(|(_, named)| id(&made[named])));
        made.insert(k, line(&alice, k, THEN + k as u64 * S, &after));
    }
    made
}

/// A line of `who` in the lobby with this text.
fn texted(who: &Who, n: u16, at_ms: u64, expire: u32, text: &str) -> RoomLine {
    let mut salt = [0; 16];
    salt[..2].copy_from_slice(&n.to_le_bytes());
    make_room_line(
        &who.id,
        lobby(),
        salt,
        who.account,
        who.version,
        at_ms,
        expire,
        text,
        None,
        &[],
    )
    .unwrap()
}

impl Device {
    /// A device that took these lines of `made` as history.
    fn holding(keep: u32, made_here: bool, made: &BTreeMap<u16, RoomLine>, held: &[u16]) -> Device {
        let mut device = Device::new(keep, made_here);
        for n in held {
            device.line(&made[n], &reads(&who(1), 0), History, NOW);
        }
        device
    }

    /// What it asks of `peers` peers now, for ten lines.
    fn ask(&mut self, peers: u32) -> Option<RoomAsk> {
        self.room.ask(peers, NOW, 10)
    }

    /// Takes the answer of peer `from`: what became of its notes, and of its lines.
    fn answer(
        &mut self,
        ask: &RoomAsk,
        answer: &RoomAnswer,
        from: u32,
    ) -> (Vec<Outcome>, Vec<Outcome>) {
        self.answer_read(ask, answer, from, everyone)
    }

    /// The same, the caller knowing of the writers what `writer` says.
    fn answer_read(
        &mut self,
        ask: &RoomAsk,
        answer: &RoomAnswer,
        from: u32,
        writer: impl Fn(Account, u32, u64) -> Option<Writer>,
    ) -> (Vec<Outcome>, Vec<Outcome>) {
        let took = self.room.take_answer(ask, answer, from, NOW, writer);
        self.write(took.writes);
        (took.notes, took.lines)
    }
}

#[test]
fn the_newest_gap_is_asked_first_and_one_that_an_answer_left_as_it_was_is_passed_over() {
    // Nine lines, each naming the one before it, and line 9 naming line 7 too. The device holds 1, 2, 5, 6, 8
    // and 9: it misses 4 (named by 5), 7 (named by 8 and by 9), and 3, which nothing it holds names.
    let made = chain(9, &[(9, 7)]);
    let (i, k) = (|n: u16| id(&made[&n]), |n: u16| key(&made[&n]));
    let mut device = Device::holding(16, false, &made, &[1, 2, 5, 6, 8, 9]);
    // Nobody to ask: nothing is asked.
    assert_eq!(device.ask(0), None);
    // THE NEWEST GAP: from the slot below the lowest of the lines in a row that name a message it does not know
    // (8 and 9), up to that line. WANTED: what the newest lines name first, each id once.
    let first = asks(&[i(7), i(4)], Some((Some(k(6)), k(8))), 10);
    assert_eq!(device.ask(3), Some(first.clone()));
    // AN ANSWER LEAVES THE GAP AS IT WAS: the gap is passed over, and what the lines above it name is asked for
    // no more. (The answer is taken twice: the second time changes nothing.)
    for _ in 0..2 {
        device.answer(&first, &nothing(false), 0);
    }
    let second = asks(&[i(4)], Some((Some(k(2)), k(5))), 10);
    assert_eq!(device.ask(3), Some(second.clone()));
    // An answer with a note by a writer the caller knows nothing of: the gap is not passed over for it.
    let strange = RoomAnswer {
        notes: vec![delete(&who(3), THEN + 3 * S, [3; 16])],
        ..nothing(false)
    };
    device.answer_read(&second, &strange, 0, |_, _, _| None);
    assert_eq!(device.ask(3), Some(second.clone()));
    // A peer gives line 3, which stands in the gap, and not line 4: the gap is another now, and it is asked.
    let some = RoomAnswer {
        lines: vec![made[&3].clone()],
        ..nothing(false)
    };
    assert_eq!(device.answer(&second, &some, 0), (vec![], vec![KEPT]));
    let third = asks(&[i(4)], Some((Some(k(3)), k(5))), 10);
    assert_eq!(device.ask(3), Some(third.clone()));
    // Nothing comes for it. No gap is left to ask, so what lies below the floor is asked, of the one peer
    // there is now: that is the request `earlier` reads.
    device.answer(&third, &nothing(false), 0);
    let below = asks(&[], Some((None, k(1))), 10);
    assert_eq!(
        (device.ask(1), device.room.earlier(1, NOW, WAIT)),
        (Some(below), Earlier::Arriving)
    );
    // While that request stands nothing is asked again; and an answer to a gap's ask is not counted for it.
    device.answer(&third, &nothing(false), 0);
    assert_eq!(
        (device.ask(1), device.room.earlier(1, NOW, WAIT)),
        (None, Earlier::Arriving)
    );
    // A LINE COMES that names a message nobody knows: the ids missed are others than when all that was noted, so
    // it is forgotten, and the newest gap is asked first again. (Lines 8, 9 and 11 name into it, in a row.)
    let eleven = line(&who(1), 11, THEN + 11 * S, &[i(9), [9; 16]]);
    device.line(&eleven, &reads(&who(1), 0), History, NOW);
    assert_eq!(
        device.ask(3),
        Some(asks(&[[9; 16], i(7), i(4)], Some((Some(k(6)), k(8))), 10))
    );
    // WITH THE EDGE SET (three slots, and line 1 left for the bound): a gap above it is asked like any other;
    // what the lowest line names is what the bound dropped; and nothing below the floor is ever asked.
    let mut small = Device::holding(3, false, &made, &[1, 2, 3, 5]);
    let gap = asks(&[i(4)], Some((Some(k(3)), k(5))), 10);
    assert_eq!(small.ask(3), Some(gap.clone()));
    small.answer(&gap, &nothing(false), 0);
    assert_eq!(small.ask(3), None);
}

#[test]
fn what_lies_below_the_floor_is_asked_once_and_each_peer_asked_is_counted_once() {
    let alice = who(1);
    let by = reads(&alice, 0);
    let lone = line(&alice, 50, THEN + 50 * S, &[]);
    let below = asks(&[], Some((None, key(&lone))), 10);
    // A device that holds one line, which names nothing.
    let holding = || {
        let mut device = Device::new(8, false);
        device.line(&lone, &by, History, NOW);
        device
    };
    let state = |device: &Device, peers: u32| device.room.earlier(peers, NOW, WAIT);
    // THREE PEERS. Before it asks, more may lie there; asked, it is arriving.
    let mut device = holding();
    assert_eq!(
        (state(&device, 3), device.ask(3), state(&device, 3)),
        (Earlier::More, Some(below.clone()), Earlier::Arriving)
    );
    // Peer 0 has nothing, and says so twice; peer 1 has nothing: two of the three have answered.
    for from in [0, 0, 1] {
        device.answer(&below, &nothing(false), from);
    }
    assert_eq!(state(&device, 3), Earlier::Arriving);
    // A peer that was not asked is not counted, whatever it says.
    device.answer(&below, &nothing(true), 5);
    assert_eq!(state(&device, 3), Earlier::Arriving);
    // Peer 2 says that nothing is earlier. Every peer asked has answered: the room starts here.
    device.answer(&below, &nothing(true), 2);
    assert_eq!(state(&device, 3), Earlier::Start);
    // NEVER WHILE A NAMED MESSAGE IS MISSING. A device whose only line names a message it does not hold asks
    // for it by its id with what lies below, and is told the same.
    let naming = line(&alice, 51, THEN + 51 * S, &[[9; 16]]);
    let mut missing = Device::new(8, false);
    missing.line(&naming, &by, History, NOW);
    let wanting = asks(&[[9; 16]], Some((None, key(&naming))), 10);
    assert_eq!(missing.ask(1), Some(wanting.clone()));
    missing.answer(&wanting, &nothing(true), 0);
    assert_eq!((state(&missing, 1), missing.ask(1)), (Earlier::None, None));
    // THE WAIT PASSES and no peer has answered: none.
    let mut waiting = holding();
    waiting.ask(3);
    assert_eq!(waiting.room.earlier(3, NOW + WAIT, WAIT), Earlier::None);
    // A PEER GAVE: a delete of a message nobody here holds, dated where the ask reaches. It is kept; the oldest
    // slot and the ids missed are what they were, so the request stands, and since more may lie behind what was
    // given, it is asked again.
    let gave = RoomAnswer {
        notes: vec![delete(&who(3), THEN, [7; 16])],
        ..nothing(false)
    };
    let mut given = holding();
    given.ask(1);
    assert_eq!(
        (
            given.answer(&below, &gave, 0),
            state(&given, 1),
            given.ask(1),
            state(&given, 1)
        ),
        (
            (vec![KEPT], vec![]),
            Earlier::More,
            Some(below.clone()),
            Earlier::Arriving
        )
    );
    // A REQUEST THAT BROUGHT NOTHING (both peers had none: the state is None) IS NOT FOR EVER. A line comes that
    // is older than the oldest: the request was made of another state. Or a peer comes that was not asked.
    let over = || {
        let mut device = holding();
        device.ask(2);
        for from in 0..2 {
            device.answer(&below, &nothing(false), from);
        }
        device
    };
    let (mut changed, mut joined) = (over(), over());
    changed.line(&line(&alice, 40, THEN + 40 * S, &[]), &by, History, NOW);
    joined.room.peer_came();
    assert_eq!([state(&changed, 2), state(&joined, 2)], [Earlier::More; 2]);
    // MORE PEERS THAN 64 are asked as 64: when 64 have answered, the request is over.
    let mut many = holding();
    many.ask(100);
    for from in 0..64 {
        many.answer(&below, &nothing(false), from);
    }
    assert_eq!(state(&many, 100), Earlier::None);
    // A DEVICE THAT HOLDS NOTHING asks for everything, and its one peer says that the room starts here.
    let mut empty = Device::new(8, false);
    let first = empty.ask(1).unwrap();
    empty.answer(&first, &nothing(true), 0);
    assert_eq!(
        (first, state(&empty, 1)),
        (asks(&[], Some(ALL), 10), Earlier::Start)
    );
}

#[test]
fn an_answer_gives_the_wanted_and_the_range_from_its_newest_end_and_only_what_its_page_reads() {
    let (alice, carol) = (who(1), who(3));
    let by = reads(&alice, 0);
    let admin = reads(&carol, RIGHT_DELETE | RIGHT_PIN);
    let made = chain(9, &[]);
    let (i, k) = (|n: u16| id(&made[&n]), |n: u16| key(&made[&n]));
    // The answerer holds the nine lines and a tenth, which ends a second after NOW. Lines 4 and 8 were taken
    // back; a delete of a message it never held is a mark; line 2 is pinned. It is asked a second after NOW.
    let ended = lined(&alice, 10, NOW - S, 2, None, &[]);
    let at = |halves: u64| THEN + 100 * S + halves * S / 2;
    let gone4 = delete(&carol, at(0), i(4));
    let gone8 = delete(&carol, at(1), i(8));
    let mark = delete(&carol, at(2), [7; 16]);
    let pinning = pin(&carol, at(4), Some(i(2)));
    let answerer = |made_here: bool| {
        let mut device = Device::new(32, made_here);
        device.line(&ended, &by, Live, NOW - S);
        for n in 1..=9 {
            device.line(&made[&n], &by, History, NOW);
        }
        for note in [&gone4, &gone8, &mark, &pinning] {
            device.note(note, &admin, History, NOW);
        }
        device
    };
    // One made the room: what lies before its oldest line is the start. The other does not know.
    let (device, other) = (answerer(true), answerer(false));
    let give = |device: &Device, ask: &RoomAsk| device.room.answer(ask, 0, NOW + S, WAIT);
    let answer = |notes: &[&RoomNote], lines: &[u16], whole: bool, start: bool| {
        Some(RoomAnswer {
            room: lobby().clone(),
            notes: notes.iter().map(|note| (*note).clone()).collect(),
            lines: lines.iter().map(|n| made[n].clone()).collect(),
            whole,
            start,
        })
    };
    // BY THEIR IDS: a line; of a line that was taken back, the delete note; of a marked one, the note; of one
    // that has ended and of one unknown, nothing.
    let wanted = asks(&[i(3), i(4), [7; 16], id(&ended), [9; 16]], None, 10);
    assert_eq!(
        give(&device, &wanted),
        answer(&[&gone4, &mark], &[3], true, false)
    );
    // A RANGE: the lines that stand inside it, the newest first, neither end with them. A line that is wanted
    // too is given once.
    let range = Some((Some(k(5)), k(9)));
    assert_eq!(
        [
            give(&device, &asks(&[], range, 10)),
            give(&device, &asks(&[i(6)], range, 10))
        ],
        [
            answer(&[], &[7, 6], true, false),
            answer(&[], &[6, 7], true, false)
        ]
    );
    // AS MANY LINES AS ASKED FOR: then it is not whole, and does not say where the room starts.
    let two = asks(&[], Some((None, k(6))), 2);
    assert_eq!(give(&device, &two), answer(&[], &[5, 3], false, false));
    // WHOLE, down from line 3, by the device that made the room: the room starts there. Another device does not
    // say so.
    let low = asks(&[], Some((None, k(3))), 10);
    assert_eq!(
        [give(&device, &low), give(&other, &low)],
        [
            answer(&[], &[2, 1], true, true),
            answer(&[], &[2, 1], true, false)
        ]
    );
    // THE NOTES DATED INSIDE THE RANGE, the times of its two ends with them: the pin note; the delete notes of
    // lines this device held, the newest first; then those of lines it never held.
    let dated = |from: u64, to: u64| {
        let place = |halves: u64| RoomKey {
            at_ms: at(halves),
            id: [0; 16],
        };
        give(
            &device,
            &asks(&[], Some((Some(place(from)), place(to))), 10),
        )
    };
    assert_eq!(
        [dated(0, 1), dated(1, 2), dated(2, 4), dated(3, 3)],
        [
            answer(&[&gone8, &gone4], &[], true, false),
            answer(&[&gone8, &mark], &[], true, false),
            answer(&[&pinning, &mark], &[], true, false),
            answer(&[], &[], true, false)
        ]
    );
    // A FIRST ASK (its range is everything): the pin note and the pinned line before anything else.
    let first = asks(&[], Some(ALL), 3);
    assert_eq!(
        give(&device, &first),
        answer(&[&pinning, &gone8, &gone4, &mark], &[2, 9, 7], false, false)
    );
    // An ask for another room is not answered.
    let elsewhere = RoomAsk {
        room: named("other").clone(),
        ..first
    };
    assert_eq!(give(&device, &elsewhere), None);
}

#[test]
fn an_answer_is_held_to_one_frame_and_says_that_it_is_not_whole() {
    let (alice, carol) = (who(1), who(3));
    let by = reads(&alice, 0);
    let admin = reads(&carol, RIGHT_DELETE | RIGHT_PIN);
    // A line of alice dated `n` seconds in, with a text of `len` bytes; one as long as a line can be.
    let long = |n: u16, len: usize| texted(&alice, n, THEN + n as u64 * S, 0, &"x".repeat(len));
    let full = |n: u16| long(n, MAX_ROOM_TEXT);
    let answer = |notes: Vec<RoomNote>, lines: Vec<RoomLine>| RoomAnswer {
        room: lobby().clone(),
        notes,
        lines,
        whole: false,
        start: false,
    };
    let packed = |answer: RoomAnswer| psio::to_pssz(&answer).len();
    // THE PIN NOTE AND THE PINNED LINE GO IN FIRST. Line 1 (pinned) and lines 5 to 10 are as long as a line can
    // be, and line 4 is cut so that those and it fill an answer to the byte WITHOUT the note. So with the note
    // line 4 does not go in; and no line after one that did not, short as lines 3 and 2 are.
    let one = full(1);
    let pinning = pin(&carol, THEN + 20 * S, Some(id(&one)));
    let mut lines = vec![one];
    lines.extend((5..=10).rev().map(full));
    let over = packed(answer(vec![], [lines.clone(), vec![full(4)]].concat())) - MAX_ROOM_ANSWER;
    let four = long(4, MAX_ROOM_TEXT - over);
    let mut device = Device::new(32, false);
    for line in lines.iter().chain([&four, &long(3, 1), &long(2, 1)]) {
        device.line(line, &by, History, NOW);
    }
    device.note(&pinning, &admin, History, NOW);
    let all = asks(&[], Some(ALL), 64);
    assert_eq!(
        device.room.answer(&all, 0, NOW, WAIT),
        Some(answer(vec![pinning], lines))
    );
    // AT MOST 65 NOTES: of seventy deletes of messages nobody holds, a second apart, the newest.
    let mut marked = Device::new(128, false);
    let deletes: Vec<RoomNote> = (1..=70u8)
        .map(|n| delete(&carol, THEN + n as u64 * S, [n; 16]))
        .collect();
    for note in &deletes {
        marked.note(note, &admin, History, NOW);
    }
    let newest: Vec<RoomNote> = deletes
        .iter()
        .rev()
        .take(MAX_ANSWER_NOTES)
        .cloned()
        .collect();
    assert_eq!(
        marked.room.answer(&all, 0, NOW, WAIT),
        Some(answer(newest, vec![]))
    );
    // AND NO NOTE AFTER ONE THAT DID NOT GO IN. Eight lines and the SHORTER of two delete notes fill an answer
    // to the byte. The longer one is tried first (it is of a line this device held), and does not go in.
    let short = delete(&carol, THEN + 30 * S, [7; 16]);
    let held = long(20, 1);
    let longer = own_delete(&alice, THEN + 40 * S, &held);
    let lines: Vec<RoomLine> = (12..=18).rev().map(full).collect();
    let filled = answer(
        vec![short.clone()],
        [lines.clone(), vec![full(11)]].concat(),
    );
    let cut = long(11, MAX_ROOM_TEXT - (packed(filled) - MAX_ROOM_ANSWER));
    let mut device = Device::new(32, false);
    for line in lines.iter().chain([&cut, &held]) {
        device.line(line, &by, History, NOW);
    }
    device.note(&short, &admin, History, NOW);
    device.note(&longer, &by, History, NOW);
    let before = RoomKey {
        at_ms: THEN + 50 * S,
        id: [0; 16],
    };
    assert_eq!(
        device
            .room
            .answer(&asks(&[], Some((None, before)), 64), 0, NOW, WAIT),
        Some(answer(vec![], [lines, vec![cut]].concat()))
    );
}

#[test]
fn from_an_answer_only_what_was_asked_is_taken() {
    let (alice, carol) = (who(1), who(3));
    let made = chain(9, &[]);
    let (i, k) = (|n: u16| id(&made[&n]), |n: u16| key(&made[&n]));
    let at = |seconds: u64| THEN + seconds * S;
    let not_asked = Outcome::Left(Why::NotAsked);
    // The device holds 1, 2, 5, 6 and 9. It asks for 8 and 4 by their ids, and for the newest gap: between 6
    // and 9.
    let mut device = Device::holding(16, false, &made, &[1, 2, 5, 6, 9]);
    let ask = device.ask(1).unwrap();
    let answer = RoomAnswer {
        notes: vec![
            // It names a wanted id, though it is dated outside the range: taken.
            delete(&carol, at(200), i(8)),
            // Dated inside the range: taken.
            delete(&carol, at(6), [6; 16]),
            // Neither, and a pin note dated outside: not asked for.
            delete(&carol, at(2), [2; 16]),
            pin(&carol, at(300), Some(i(1))),
        ],
        // Wanted by its id, though it stands outside the range; inside the range, though not wanted; neither.
        lines: vec![made[&4].clone(), made[&7].clone(), made[&3].clone()],
        ..nothing(false)
    };
    assert_eq!(
        device.answer(&ask, &answer, 0),
        (
            vec![KEPT, KEPT, not_asked, not_asked],
            vec![KEPT, KEPT, not_asked]
        )
    );
    // THE TWO ENDS of a range are not inside it. A note dated at the time of either is.
    let ends = asks(&[], Some((Some(k(3)), k(6))), 10);
    let answer = RoomAnswer {
        notes: vec![
            delete(&carol, at(3), [3; 16]),
            delete(&carol, at(6), [6; 16]),
        ],
        lines: vec![made[&3].clone(), made[&4].clone(), made[&6].clone()],
        ..nothing(false)
    };
    assert_eq!(
        Device::new(16, false).answer(&ends, &answer, 0),
        (vec![KEPT, KEPT], vec![not_asked, KEPT, not_asked])
    );
    // ANOTHER ROOM'S: nothing is taken of an answer that names another room, nor of one handed in with another
    // room's ask.
    let elsewhere = named("other").clone();
    let theirs = RoomAnswer {
        room: elsewhere.clone(),
        ..answer.clone()
    };
    let other_ask = RoomAsk {
        room: elsewhere,
        ..ends.clone()
    };
    let none = (vec![not_asked; 2], vec![not_asked; 3]);
    let mut fresh = Device::new(16, false);
    assert_eq!(
        [
            fresh.answer(&ends, &theirs, 0),
            fresh.answer(&other_ask, &answer, 0)
        ],
        [none.clone(), none]
    );
    // THE TIME IS HANDED IN WITH AN ANSWER TOO: a line whose end has come by then is ended before anything is
    // taken, so a delete of it changes nothing. And the head is written when an answer changes it (the pin).
    let mut device = Device::new(16, false);
    let short = lined(&alice, 20, NOW, 5, None, &[]);
    device.line(&short, &reads(&alice, 0), Live, NOW);
    let answer = RoomAnswer {
        notes: vec![
            delete(&carol, NOW + S, id(&short)),
            pin(&carol, NOW + S, Some(id(&short))),
        ],
        ..nothing(false)
    };
    let took =
        device
            .room
            .take_answer(&asks(&[], Some(ALL), 10), &answer, 0, NOW + 5 * S, everyone);
    device.write(took.writes);
    assert_eq!(
        (took.notes, device.stored()),
        (
            vec![Outcome::Left(Why::LineEnded), KEPT],
            device.room.rows()
        )
    );
}

#[test]
fn two_notes_of_one_answer_that_change_one_row_have_it_written_once() {
    let (alice, carol) = (who(1), who(3));
    let lone = line(&alice, 50, THEN + 50 * S, &[]);
    let mut device = Device::new(8, false);
    device.line(&lone, &reads(&alice, 0), History, NOW);
    // An answer holds two deletes of the line: an administrator's, and a newer one of its author. Both are
    // taken, the second in the place of the first; and the store is told of the line's row, row 1, once.
    let answer = RoomAnswer {
        notes: vec![
            delete(&carol, THEN + 60 * S, id(&lone)),
            own_delete(&alice, THEN + 70 * S, &lone),
        ],
        ..nothing(false)
    };
    let first = asks(&[], Some(ALL), 10);
    let took = device.room.take_answer(&first, &answer, 0, NOW, everyone);
    let put: Vec<u32> = took.writes.put.iter().map(|row| row.n).collect();
    assert_eq!((took.notes, put), (vec![KEPT, KEPT], vec![1]));
}

#[test]
fn nothing_is_taken_of_a_writer_the_caller_knows_nothing_of_until_it_does() {
    let (alice, carol) = (who(1), who(3));
    let lone = line(&alice, 50, THEN + 50 * S, &[]);
    let mut device = Device::new(8, false);
    device.line(&lone, &reads(&alice, 0), History, NOW);
    let ask = device.ask(1).unwrap();
    // The one peer's answer holds a delete by carol, of whom the caller knows nothing yet: it is not taken, and
    // the answer is not counted. The request stays open for it.
    let answer = RoomAnswer {
        notes: vec![delete(&carol, THEN, [7; 16])],
        ..nothing(false)
    };
    let only_alice = |author: Account, version: u32, at_ms: u64| {
        everyone(author, version, at_ms).filter(|_| author == alice.account)
    };
    assert_eq!(
        (
            device.answer_read(&ask, &answer, 0, only_alice),
            device.room.earlier(1, NOW, WAIT)
        ),
        (
            (vec![Outcome::Left(Why::UnknownWriter)], vec![]),
            Earlier::Arriving
        )
    );
    // The caller has read of carol. The same answer again: taken, and counted as one that gave.
    assert_eq!(
        (
            device.answer(&ask, &answer, 0),
            device.room.earlier(1, NOW, WAIT)
        ),
        ((vec![KEPT], vec![]), Earlier::More)
    );
}

#[test]
fn the_pinned_message_is_asked_for_by_its_id_until_an_answer_did_not_bring_it() {
    let (bob, carol) = (who(2), who(3));
    let made = chain(3, &[]);
    let mut device = Device::holding(8, false, &made, &[1, 2, 3]);
    // What lies below was asked of the one peer, which had nothing: there is nothing to ask.
    let below = device.ask(1).unwrap();
    device.answer(&below, &nothing(false), 0);
    assert_eq!(device.ask(1), None);
    // A pin note comes that names a line of bob this device does not hold: it is asked for by its id.
    let far = line(&bob, 77, THEN + 2 * S + S / 2, &[]);
    let pinning = pin(&carol, NOW, Some(id(&far)));
    device.note(&pinning, &reads(&carol, RIGHT_PIN), Live, NOW);
    let wanted = asks(&[id(&far)], None, 10);
    assert_eq!(device.ask(1), Some(wanted.clone()));
    // An answer to an ask that did not name it changes nothing of that.
    device.answer(&below, &nothing(false), 0);
    assert_eq!(device.ask(1), Some(wanted.clone()));
    // An answer brings it, and the caller knows nothing of bob yet: it is not taken, and is asked for again.
    let brings = RoomAnswer {
        lines: vec![far.clone()],
        ..nothing(false)
    };
    let not_bob = |author: Account, version: u32, at_ms: u64| {
        everyone(author, version, at_ms).filter(|_| author != bob.account)
    };
    assert_eq!(
        (
            device.answer_read(&wanted, &brings, 0, not_bob),
            device.ask(1)
        ),
        (
            (vec![], vec![Outcome::Left(Why::UnknownWriter)]),
            Some(wanted.clone())
        )
    );
    // An answer does not bring it: it is asked for no more,
    device.answer(&wanted, &nothing(false), 0);
    assert_eq!(device.ask(1), None);
    // until a peer comes that was not asked: then everything is asked again, what lies below with it.
    device.room.peer_came();
    let again = RoomAsk {
        range: below.range,
        ..wanted
    };
    assert_eq!(device.ask(1), Some(again.clone()));
    // IT COMES, by its id (it stands above what the range asks): a page reads the pinned line, and it is asked
    // for no more. The peer gave, so what lies below is asked again.
    assert_eq!(device.answer(&again, &brings, 0), (vec![], vec![KEPT]));
    assert_eq!(
        (device.pinned(NOW), device.ask(1)),
        (Some((id(&far), Some(77))), Some(below))
    );
}

#[test]
fn a_device_that_asks_until_nothing_is_left_to_ask_reads_what_its_peer_reads() {
    let people = [who(1), who(2), who(3)];
    let admin = reads(&people[2], RIGHT_DELETE | RIGHT_PIN);
    for seed in 1..=8u64 {
        let mut draw = Draw(seed);
        // THE PEER made the room. Its history, drawn: lines of alice and of bob, a second apart, each naming the
        // one or the two before it; lines taken back by their authors; deletes of messages nobody holds; pins.
        let mut peer = Device::new(512, true);
        let mut lines: Vec<(usize, RoomLine)> = vec![];
        for step in 1..=90u16 {
            let at_ms = THEN + step as u64 * S;
            match draw.below(8) {
                5 if !lines.is_empty() => {
                    let (who, line) = &lines[draw.below(lines.len())];
                    let note = own_delete(&people[*who], at_ms, line);
                    peer.note(&note, &reads(&people[*who], 0), History, NOW);
                }
                6 => {
                    let note = delete(&people[2], at_ms, [step as u8; 16]);
                    peer.note(&note, &admin, History, NOW);
                }
                7 if !lines.is_empty() => {
                    let named = id(&lines[draw.below(lines.len())].1);
                    let named = Some(named).filter(|_| draw.below(4) > 0);
                    peer.note(&pin(&people[2], at_ms, named), &admin, History, NOW);
                }
                _ => {
                    let who = draw.below(2);
                    let after: Vec<Id> = lines
                        .iter()
                        .rev()
                        .take(1 + draw.below(2))
                        .map(|(_, line)| id(line))
                        .collect();
                    let line = line(&people[who], step, at_ms, &after);
                    peer.line(&line, &reads(&people[who], 0), History, NOW);
                    lines.push((who, line));
                }
            }
        }
        // THE ASKER holds nothing, and asks for a few lines at a time until there is nothing to ask.
        let most = 3 + (seed % 5) as u32;
        let mut asker = Device::new(512, false);
        let mut rounds = 0;
        while let Some(ask) = asker.room.ask(1, NOW, most) {
            let answer = peer.room.answer(&ask, 0, NOW, WAIT).unwrap();
            asker.answer(&ask, &answer, 0);
            rounds += 1;
            assert!(rounds < 400, "seed {seed}: {ask:?}");
        }
        // It reads the lines and the pin its peer reads, and knows where the room starts.
        assert_eq!(
            (
                asker.shown(NOW),
                asker.pinned(NOW),
                asker.room.earlier(1, NOW, WAIT)
            ),
            (peer.shown(NOW), peer.pinned(NOW), Earlier::Start),
            "seed {seed}"
        );
    }
}

#[test]
fn an_answer_never_holds_a_line_its_holder_would_not_show_and_goes_whole_in_one_frame() {
    let (alice, carol) = (who(1), who(3));
    let by = reads(&alice, 0);
    for seed in 1..=6u64 {
        let mut draw = Draw(seed);
        let mut device = Device::new(64, seed % 2 == 0);
        // Forty lines, a second apart, the last a second before NOW, each taken at its time: texts of up to the
        // most bytes; one in four ends two seconds after it was written, the last among them; some are taken
        // back; one is pinned.
        let mut ids: Vec<Id> = vec![[9; 16]];
        let mut keys = vec![];
        for n in 1..=40u16 {
            let at_ms = NOW - (41 - n as u64) * S;
            let text = "x".repeat([1, 40, 700, MAX_ROOM_TEXT][draw.below(4)]);
            let expire = if n == 40 {
                2
            } else {
                [0, 0, 0, 2][draw.below(4)]
            };
            let line = texted(&alice, n, at_ms, expire, &text);
            device.line(&line, &by, History, at_ms);
            ids.push(id(&line));
            keys.push(key(&line));
            if draw.below(6) == 0 {
                device.note(&own_delete(&alice, at_ms, &line), &by, History, at_ms);
            }
        }
        let pinned = ids[1 + draw.below(40)];
        let pinning = pin(&carol, NOW - 2 * S, Some(pinned));
        device.note(&pinning, &reads(&carol, RIGHT_PIN), History, NOW - S);
        // It is asked ten seconds after NOW: what ended meanwhile is in the value still, and is not read.
        let now = NOW + 10 * S;
        let shown: Vec<Id> = device.room.lines(now).iter().map(|line| line.id).collect();
        for round in 0..60u64 {
            // An ask as a peer may send it: ids of every kind; a range between any two places, the wrong way
            // round too; any number of lines.
            let wanted: Vec<Id> = (0..draw.below(9))
                .map(|_| ids[draw.below(ids.len())])
                .collect();
            let mut place = || [keys[draw.below(keys.len())], ALL.1][draw.below(8) / 7];
            let range = match (round % 4, place(), place()) {
                (0, _, _) => None,
                (1, _, before) => Some((None, before)),
                (_, after, before) => Some((Some(after), before)),
            };
            let ask = asks(&wanted, range, (round * 7 % 80) as u32);
            let answer = device.room.answer(&ask, 0, now, WAIT).unwrap();
            assert!(
                answer.lines.iter().all(|line| shown.contains(&id(line))),
                "seed {seed}: {ask:?}"
            );
            let frame = ChatWire::RoomAnswer(answer.clone()).pack_call(round);
            assert!(
                frame.is_ok_and(|frame| schema::open(Carrier::Room, &frame)
                    == Ok((ChatWire::RoomAnswer(answer), Some(round)))),
                "seed {seed}: {ask:?}"
            );
        }
    }
}

#[test]
fn at_most_64_ids_are_asked_for_at_once_those_the_newest_lines_name() {
    let alice = who(1);
    // Thirty lines, each naming three messages that nobody holds: ninety ids are missed.
    let named = |n: u16| [1, 2, 3].map(|k| [n as u8 * 4 + k; 16]);
    let mut device = Device::new(64, false);
    for n in 1..=30 {
        let line = line(&alice, n, THEN + n as u64 * S, &named(n));
        device.line(&line, &reads(&alice, 0), History, NOW);
    }
    let newest: Vec<Id> = (1..=30).rev().flat_map(named).take(64).collect();
    let ask = device.ask(1).unwrap();
    assert_eq!(
        (ask.wanted.clone(), unpack::<RoomAsk>(&pack(&ask).unwrap())),
        (newest, Ok(ask))
    );
}

#[test]
fn what_a_value_asks_for_by_id_is_what_the_judge_says_is_missing() {
    let made = chain(40, &[(9, 3), (17, 2), (30, 11), (31, 11)]);
    let admin = reads(&who(3), RIGHT_DELETE);
    for seed in 1..=20u64 {
        let mut draw = Draw(seed);
        // Two of every three lines are held, and one line that is not held is known as taken back.
        let held: Vec<u16> = (1..=40).filter(|_| draw.below(3) > 0).collect();
        let mut device = Device::holding(64, false, &made, &held);
        let mut known: Vec<(Id, Vec<Id>)> = held
            .iter()
            .map(|n| (id(&made[n]), made[n].line.after.to_vec()))
            .collect();
        let gone = 1 + draw.below(40) as u16;
        if !held.contains(&gone) {
            let note = delete(&who(3), NOW, id(&made[&gone]));
            device.note(&note, &admin, History, NOW);
            known.push((id(&made[&gone]), vec![]));
        }
        let mut wanted = device.ask(1).map(|ask| ask.wanted).unwrap_or_default();
        wanted.sort();
        assert_eq!(
            wanted,
            missing(known.iter().map(|(id, after)| (id, after.as_slice()))),
            "seed {seed}"
        );
    }
}

// ------------------------------------------------------------ the floor

impl Device {
    /// The numbers of the lines before which a page is told that something is missing.
    fn gaps(&self, now: u64) -> Vec<u16> {
        let lines = self.room.lines(now);
        let gaps = lines.iter().filter(|line| line.gap);
        gaps.map(|line| line.text.parse().unwrap()).collect()
    }
}

#[test]
fn what_lies_below_the_floor_is_asked_in_order_and_a_line_that_came_before_its_turn_stands_apart() {
    let (alice, carol) = (who(1), who(3));
    let admin = reads(&carol, RIGHT_DELETE | RIGHT_PIN);
    let seen = Outcome::Dropped(Dropped::Seen);
    // THE PEER made the room and holds nine lines, each naming the one before it, and line 8 naming line 3 too.
    // Line 7 was taken back, and line 1 is pinned (by a note dated between lines 1 and 2).
    let made = chain(9, &[(8, 3)]);
    let (i, k) = (|n: u16| id(&made[&n]), |n: u16| key(&made[&n]));
    let mut peer = Device::holding(16, true, &made, &[1, 2, 3, 4, 5, 6, 7, 8, 9]);
    let gone = own_delete(&alice, THEN + 20 * S, &made[&7]);
    peer.note(&gone, &reads(&alice, 0), History, NOW);
    peer.note(
        &pin(&carol, THEN + S + S / 2, Some(i(1))),
        &admin,
        History,
        NOW,
    );
    // THE ASKER holds nothing, and asks for three lines at a time: what it asks, and what became of the lines
    // of the answer.
    let mut asker = Device::new(16, false);
    let round = |asker: &mut Device| {
        let ask = asker.room.ask(1, NOW, 3)?;
        let answer = peer.room.answer(&ask, 0, NOW, WAIT).unwrap();
        let took = asker.answer(&ask, &answer, 0);
        Some((ask, took.1))
    };
    // A FIRST ASK. The pinned line comes before its turn, then the two newest lines: the floor is at line 8,
    // and line 1 stands apart.
    assert_eq!(
        (round(&mut asker), asker.shown(NOW)),
        (
            Some((asks(&[], Some(ALL), 3), vec![KEPT; 3])),
            vec![1, 8, 9]
        )
    );
    // BELOW THE FLOOR is what it asks next, not below line 1; and line 3 by its id, which line 8 names. The
    // floor is written: the value made again from its rows asks the same.
    let second = asks(&[i(3)], Some((None, k(8))), 3);
    let mut again = HeldRoom::from_rows(lobby(), asker.stored()).unwrap();
    assert_eq!(again.ask(1, NOW, 3), Some(second.clone()));
    // Line 3 comes for its id, before its turn, and lines 6 and 5 in theirs: the floor is at line 5. A page is
    // told that something is missing before line 3, which names a message nobody here knows, and before line 5:
    // lines stand apart below it.
    assert_eq!(
        (round(&mut asker), asker.shown(NOW), asker.gaps(NOW)),
        (
            Some((second, vec![KEPT; 3])),
            vec![1, 3, 5, 6, 8, 9],
            vec![3, 5]
        )
    );
    // Line 4 for its id; then line 3, which is held, and line 2, in their turn: the floor comes down past the
    // one to the other. Line 1 stands apart still.
    assert_eq!(
        (round(&mut asker), asker.gaps(NOW)),
        (
            Some((asks(&[i(4)], Some((None, k(5))), 3), vec![KEPT, seen, KEPT])),
            vec![2]
        )
    );
    // Line 1 comes in its turn now, with the pin note, which is dated inside what was asked: the floor is
    // there, nothing stands apart, and what lies below it is to be asked.
    assert_eq!(
        (
            round(&mut asker),
            asker.gaps(NOW),
            asker.room.earlier(1, NOW, WAIT)
        ),
        (
            Some((asks(&[], Some((None, k(2))), 3), vec![seen])),
            vec![],
            Earlier::More
        )
    );
    // Nothing lies below it: the room starts there, and the asker reads what its peer reads.
    assert_eq!(
        (
            round(&mut asker),
            round(&mut asker),
            asker.shown(NOW),
            asker.room.earlier(1, NOW, WAIT)
        ),
        (
            Some((asks(&[], Some((None, k(1))), 3), vec![])),
            None,
            peer.shown(NOW),
            Earlier::Start
        )
    );
}

#[test]
fn the_floor_comes_down_only_to_a_line_that_is_held_and_came_in_its_turn() {
    let (alice, bob, carol) = (who(1), who(2), who(3));
    let by = reads(&alice, 0);
    let l = |who: &Who, n: u16| line(who, n, THEN + n as u64 * S, &[]);
    let place = |n: u16| key(&l(&alice, n));
    let below = |n: u16| Some(asks(&[], Some((None, place(n))), 10));
    let lines = |lines: &[&RoomLine]| RoomAnswer {
        lines: lines.iter().map(|line| (*line).clone()).collect(),
        ..nothing(false)
    };
    // A device that holds line 50: its floor is there. And where its floor is after a call: what it asks when
    // all it remembers of asking is forgotten.
    let holding = || {
        let mut device = Device::new(8, false);
        device.line(&l(&alice, 50), &by, History, NOW);
        device
    };
    let floor = |device: &mut Device| {
        device.room.peer_came();
        device.ask(1)
    };
    let (forty, thirty) = (l(&alice, 40), l(&alice, 30));
    let ask = below(50).unwrap();
    // IN THEIR TURN, AND HELD: lines 40 and 30 answer the ask for what lies below the floor.
    let mut plain = holding();
    plain.answer(&ask, &lines(&[&forty, &thirty]), 0);
    // A WRITER THE CALLER KNOWS NOTHING OF: line 40 is bob's. The floor stays, until the answer is taken whole.
    let mut unknown = holding();
    let theirs = lines(&[&l(&bob, 40), &thirty]);
    let not_bob = |author: Account, version: u32, at_ms: u64| {
        everyone(author, version, at_ms).filter(|_| author != bob.account)
    };
    unknown.answer_read(&ask, &theirs, 0, not_bob);
    let stays = floor(&mut unknown);
    unknown.answer(&ask, &theirs, 0);
    // NOT HELD: line 30 was taken back before it came. The floor comes down to line 40; and a line handed in by
    // itself that is not kept does not move it either.
    let mark = delete(&carol, NOW, id(&thirty));
    let marked = || {
        let mut device = holding();
        device.note(&mark, &reads(&carol, RIGHT_DELETE), History, NOW);
        device
    };
    let (mut refused, mut alone) = (marked(), marked());
    refused.answer(&ask, &lines(&[&forty, &thirty]), 0);
    alone.line(&thirty, &by, History, NOW);
    // NOT FROM THE FLOOR DOWN: an ask for a range above a place, and one for what lies below a place under the
    // floor. Line 30 is taken, and stands apart.
    let (mut inside, mut under) = (holding(), holding());
    let ranges = [Some(place(20)), None].map(|after| asks(&[], Some((after, place(45))), 10));
    let took = [
        inside.answer(&ranges[0], &lines(&[&thirty]), 0),
        under.answer(&ranges[1], &lines(&[&thirty]), 0),
    ];
    assert_eq!(
        (
            [
                floor(&mut plain),
                stays,
                floor(&mut unknown),
                floor(&mut refused),
                floor(&mut alone),
                floor(&mut inside),
                floor(&mut under)
            ],
            took
        ),
        (
            [
                below(30),
                below(50),
                below(30),
                below(40),
                below(50),
                below(50),
                below(50)
            ],
            [(vec![], vec![KEPT]), (vec![], vec![KEPT])]
        )
    );
}

#[test]
fn a_line_outside_what_was_asked_brings_no_floor_down_and_the_page_still_says_what_is_missing() {
    let alice = who(1);
    let by = reads(&alice, 0);
    let l = |n: u16, after: &[Id]| line(&alice, n, THEN + n as u64 * S, after);
    let (thirty, fifty, unheld) = (l(30, &[]), l(50, &[]), l(55, &[]));
    let sixty = l(60, &[id(&unheld)]);
    // The device holds line 50, where its floor is, and line 60, which names a line it does not hold: a gap.
    // Line 30 came for its id and stands apart below the floor: nothing between it and line 50 was asked for.
    let mut device = Device::new(8, false);
    device.line(&fifty, &by, History, NOW);
    device.line(&sixty, &by, History, NOW);
    let apart = RoomAnswer {
        lines: vec![thirty.clone()],
        ..nothing(false)
    };
    device.answer(&asks(&[id(&thirty)], None, 10), &apart, 0);
    // THE GAP'S ASK, and a peer that answers it with line 30, which stands outside what was asked. The line is
    // not taken again, and the floor stays at line 50: a page is still told that something is missing before it.
    let gap = asks(&[id(&unheld)], Some((Some(key(&fifty)), key(&sixty))), 10);
    assert_eq!(
        (
            device.ask(1),
            device.answer(&gap, &apart, 0),
            device.head().floor,
            device.gaps(NOW)
        ),
        (
            Some(gap.clone()),
            (vec![], vec![Outcome::Left(Why::NotAsked)]),
            Some(key(&fifty)),
            vec![50, 60]
        )
    );
}

// --------------------------------- the ceiling, and the notes made since

/// Above every place: where a round's first ask ends.
const LAST: RoomKey = ALL.1;

/// The ask for the notes alone that stand from the time `after_ms` on, under the place `before`.
fn notes_ask(after_ms: u64, before: RoomKey) -> RoomAsk {
    let after = RoomKey {
        at_ms: after_ms,
        id: [0; 16],
    };
    asks(&[], Some((Some(after), before)), 0)
}

/// A note's place among the notes: its time, and then its id.
fn place(note: &RoomNote) -> RoomKey {
    RoomKey {
        at_ms: note.note.at_ms,
        id: note_id(note),
    }
}

/// A delete, by its own author, of a line that nobody ever wrote (`n` tells two of one time apart): any member
/// can sign as many as it likes, and each is believed. `signed`: by its author; else by nobody.
fn made_up(who: &Who, at_ms: u64, n: u8, signed: bool) -> RoomNote {
    let mut bytes = [n; 32];
    bytes[..8].copy_from_slice(&at_ms.to_le_bytes());
    let what = RoomNoteWhat::Delete(RoomDelete {
        id: room_line_id_of(who.account, &bytes),
        signed: Some(bytes),
    });
    if signed {
        return note(who, at_ms, what);
    }
    RoomNote {
        note: RoomNoteSigned {
            room: lobby().clone(),
            author: who.account,
            author_version: who.version,
            at_ms,
            what,
        },
        sig: [0; 64],
    }
}

/// A device that was away, and the peer that was there. Both hold five lines of alice. Then carol took line 2
/// back and pinned line 4, and of the two only the peer was there to take her notes. Carol is nobody's peer.
struct Away {
    device: Device,
    peer: Device,
    made: BTreeMap<u16, RoomLine>,
    gone: RoomNote,
    pinning: RoomNote,
}

fn away() -> Away {
    let carol = who(3);
    let admin = reads(&carol, RIGHT_DELETE | RIGHT_PIN);
    let made = chain(5, &[]);
    let device = Device::holding(16, false, &made, &[1, 2, 3, 4, 5]);
    let mut peer = Device::holding(16, false, &made, &[1, 2, 3, 4, 5]);
    let gone = delete(&carol, NOW - 20 * S, id(&made[&2]));
    let pinning = pin(&carol, NOW - 10 * S, Some(id(&made[&4])));
    for note in [&gone, &pinning] {
        peer.note(note, &admin, Live, note.note.at_ms);
    }
    Away {
        device,
        peer,
        made,
        gone,
        pinning,
    }
}

/// The answer that holds these notes and nothing else.
fn noting(notes: &[&RoomNote]) -> RoomAnswer {
    RoomAnswer {
        notes: notes.iter().map(|note| (*note).clone()).collect(),
        ..nothing(false)
    }
}

impl Device {
    /// Takes the answer of peer `from` to an ask for notes: what became of its notes, and what is asked of that
    /// peer next.
    fn noted(
        &mut self,
        ask: &RoomAsk,
        answer: &RoomAnswer,
        from: u32,
    ) -> (Vec<Outcome>, Option<RoomAsk>) {
        let took = self.room.take_answer(ask, answer, from, NOW, everyone);
        self.write(took.writes);
        (took.notes, took.more)
    }

    /// Asks `peer`, whose number is `from`, this, and then whatever each of its answers says to ask it next:
    /// the asks, in their order. (No more than 200: asking without an end shows as that number.)
    fn notes_of(&mut self, peer: &Device, ask: RoomAsk, from: u32) -> Vec<RoomAsk> {
        let mut asked = vec![];
        let mut next = Some(ask);
        while let Some(ask) = next.take().filter(|_| asked.len() < 200) {
            let answer = peer.room.answer(&ask, 0, NOW, WAIT).unwrap();
            next = self.noted(&ask, &answer, from).1;
            asked.push(ask);
        }
        asked
    }
}

#[test]
fn a_round_asks_once_for_the_notes_alone_and_none_begins_with_nobody_to_ask() {
    let mut device = away().device;
    // With nobody to ask, nothing is asked and no round begins. Then, once: the notes alone (it asks for no
    // line), from the beginning, since this device has no ceiling yet. The round that was begun asks no more.
    assert_eq!(
        [
            device.room.ask_notes(0),
            device.room.ask_notes(2),
            device.room.ask_notes(2)
        ],
        [None, Some(notes_ask(0, LAST)), None]
    );
}

#[test]
fn a_peer_that_kept_the_notes_made_since_gives_them_the_newest_first_and_no_line() {
    let Away {
        peer,
        gone,
        pinning,
        ..
    } = away();
    // Five lines of the peer stand where the ask reaches: it asks for none, and none is given. The two notes are
    // all the peer has there, and it says so.
    assert_eq!(
        peer.room.answer(&notes_ask(0, LAST), 0, NOW, WAIT),
        Some(noting(&[&pinning, &gone]))
    );
}

#[test]
fn a_delete_and_a_pin_made_while_a_device_was_away_are_taken_from_a_peer_that_is_not_the_author() {
    let Away {
        mut device,
        made,
        gone,
        pinning,
        ..
    } = away();
    let ask = device.room.ask_notes(1).unwrap();
    // The answer is the peer's. The notes are carol's, and are judged as hers, by her key and her rights as the
    // caller read them from the chain: line 2 is read no more, and line 4 is the pinned one. Fewer notes than
    // an answer holds: nothing more is asked of this peer.
    assert_eq!(
        (
            device.noted(&ask, &noting(&[&pinning, &gone]), 0),
            device.shown(NOW),
            device.pinned(NOW)
        ),
        (
            (vec![KEPT, KEPT], None),
            vec![1, 3, 4, 5],
            Some((id(&made[&4]), Some(4)))
        )
    );
}

#[test]
fn the_ceiling_rises_when_a_peer_is_done_to_the_newest_note_it_gave_less_the_judges_window() {
    let Away {
        mut device,
        gone,
        pinning,
        ..
    } = away();
    let ask = device.room.ask_notes(1).unwrap();
    device.noted(&ask, &noting(&[&pinning, &gone]), 0);
    // The pin note is the newer of the two. The ceiling is written in the head; and when a peer comes that was
    // not asked, the round that begins asks from there.
    let ceiling = pinning.note.at_ms - ROOM_LIVE_WINDOW_MS;
    device.room.peer_came();
    assert_eq!(
        (device.head().ceiling, device.room.ask_notes(1)),
        (Some(ceiling), Some(notes_ask(ceiling, LAST)))
    );
}

#[test]
fn the_value_made_again_from_its_rows_has_the_ceiling_and_begins_a_round_from_it() {
    let Away {
        mut device,
        gone,
        pinning,
        ..
    } = away();
    let ask = device.room.ask_notes(1).unwrap();
    device.noted(&ask, &noting(&[&pinning, &gone]), 0);
    let written = device
        .head()
        .ceiling
        .map(|ceiling| notes_ask(ceiling, LAST));
    // THE CEILING IS WRITTEN, the round is not: the value made again from the rows is the value, has asked
    // nothing, and asks from the ceiling. The value that began its round asks no more.
    let mut again = HeldRoom::from_rows(lobby(), device.stored()).unwrap();
    assert_eq!(
        (
            written.is_some(),
            again.rows() == device.room.rows(),
            again.ask_notes(1),
            device.room.ask_notes(1)
        ),
        (true, true, written, None)
    );
}

#[test]
fn the_ceiling_does_not_rise_on_a_word_that_nothing_is_new_nor_for_a_note_that_is_not_believed() {
    let Away {
        mut device, gone, ..
    } = away();
    let ask = device.room.ask_notes(2).unwrap();
    // Peer 0 came back when this device did and has nothing to give: it is done, and gave nothing. Peer 1 gives
    // the delete under a signature that is not carol's: it is done too, and what it gave is not believed.
    let forged = RoomNote {
        sig: [7; 64],
        ..gone
    };
    let took = [
        device.noted(&ask, &nothing(false), 0),
        device.noted(&ask, &noting(&[&forged]), 1),
    ];
    let unsigned = Outcome::Dropped(Dropped::Unsigned(ClearError::BadSignature));
    // The ceiling is where it was: the peer that has the notes, when it comes, is asked from the beginning.
    device.room.peer_came();
    assert_eq!(
        (took, device.head().ceiling, device.room.ask_notes(1)),
        (
            [(vec![], None), (vec![unsigned], None)],
            None,
            Some(notes_ask(0, LAST))
        )
    );
}

#[test]
fn more_notes_than_an_answer_holds_are_asked_on_of_the_peer_that_gave_them_until_all_have_come() {
    let carol = who(3);
    let admin = reads(&carol, RIGHT_DELETE);
    // The device and its peer hold 200 lines. While the device is away an administrator takes back every one.
    let made = chain(200, &[]);
    let all: Vec<u16> = (1..=200).collect();
    let mut device = Device::holding(256, false, &made, &all);
    let mut peer = Device::holding(256, false, &made, &all);
    for n in 1..=200 {
        let gone = delete(&carol, NOW - 300 * S + n as u64 * S, id(&made[&n]));
        peer.note(&gone, &admin, History, NOW);
    }
    // Answers of 65, 65, 65 and 5 notes: after each full one the same peer is asked on, and after the last no
    // more. The device reads none of the 200 lines. The ceiling rises when the peer is done, by the newest note
    // of all it gave, which came in the first of its four answers.
    let first = device.room.ask_notes(1).unwrap();
    let asked = device.notes_of(&peer, first, 0);
    let newest = NOW - 100 * S;
    assert_eq!(
        (asked.len(), device.shown(NOW), device.head().ceiling),
        (4, vec![], Some(newest - ROOM_LIVE_WINDOW_MS))
    );
}

#[test]
fn an_answer_that_is_cut_passes_by_no_delete_of_a_line_that_its_giver_never_held() {
    let carol = who(3);
    let admin = reads(&carol, RIGHT_DELETE);
    // The device holds 75 lines; its peer held 70 of them. All 75 were taken back while the device was away: the
    // peer has 70 delete notes with its slots and, of the lines it never held, the 5 newest as marks.
    let made = chain(75, &[]);
    let (all, most): (Vec<u16>, Vec<u16>) = ((1..=75).collect(), (1..=70).collect());
    let mut device = Device::holding(128, false, &made, &all);
    let mut peer = Device::holding(128, false, &made, &most);
    for n in 1..=75 {
        let gone = delete(&carol, NOW - 300 * S + n as u64 * S, id(&made[&n]));
        peer.note(&gone, &admin, History, NOW);
    }
    // The peer's first answer is cut: 65 notes of 75. Were they in it by their kind, the cut would fall among
    // the deletes of held lines, the next ask would begin under it, and the 5 marks, dated above it, would never
    // come. By their places the marks are its first five, and the device reads none of the 75 lines.
    let first = device.room.ask_notes(1).unwrap();
    let asked = device.notes_of(&peer, first, 0);
    assert_eq!(
        (peer.count("mark"), asked.len(), device.shown(NOW)),
        (5, 2, vec![])
    );
}

#[test]
fn a_peer_that_gives_a_full_answer_every_time_is_asked_62_times_in_a_round_and_then_left() {
    let mallory = who(2);
    let mut device = Device::new(8, false);
    // MADE-UP WORK. The peer answers every ask with 65 deletes of lines nobody wrote, a millisecond apart, the
    // newest just under where the ask ends. Its first two answers are signed (any member can sign such notes:
    // they are believed, and fill the marks to their bound and no further); the others are signed by nobody.
    let mut next = device.room.ask_notes(1);
    let mut answers = 0;
    while let Some(ask) = next.take().filter(|_| answers < 200) {
        let before = ask.range.unwrap().before.at_ms.min(NOW);
        let notes = (1..=MAX_ANSWER_NOTES as u64)
            .map(|n| made_up(&mallory, before - n, 0, answers < 2))
            .collect();
        let answer = RoomAnswer {
            notes,
            whole: false,
            ..nothing(false)
        };
        // The first three answers are handed in twice, as by a caller that first had to read of a writer: an
        // answer counts once.
        if answers < 3 {
            device.noted(&ask, &answer, 0);
        }
        next = device.noted(&ask, &answer, 0).1;
        answers += 1;
    }
    // THE BOUND: as many answers as give every note that a device can hold, and after them the peer is left.
    assert_eq!(
        (answers, ROOM_NOTE_PAGES, device.count("mark")),
        (62, 62, 8)
    );
}

#[test]
fn a_peer_that_is_cut_off_after_a_full_answer_leaves_the_ceiling_where_it_was() {
    let mallory = who(2);
    let mut device = Device::new(8, false);
    let ask = device.room.ask_notes(1).unwrap();
    // A full answer of notes that are believed. More may lie under them: the peer is asked on, from where the
    // round began and under the place of the lowest note it gave. It never answers that. It was not done, so
    // the ceiling has not risen for what it gave.
    let notes: Vec<RoomNote> = (1..=MAX_ANSWER_NOTES as u64)
        .map(|n| made_up(&mallory, NOW - n, 0, true))
        .collect();
    let lowest = place(&notes[MAX_ANSWER_NOTES - 1]);
    let answer = RoomAnswer {
        notes,
        whole: false,
        ..nothing(false)
    };
    assert_eq!(
        (device.noted(&ask, &answer, 0).1, device.head().ceiling),
        (Some(notes_ask(0, lowest)), None)
    );
}

#[test]
fn an_answer_by_a_peer_that_was_not_asked_is_taken_and_counted_for_nothing() {
    let Away {
        mut device,
        gone,
        pinning,
        ..
    } = away();
    // Two peers were asked: their numbers are 0 and 1. An answer comes as peer 5's. Its notes are taken, each
    // for its own sake; the ceiling does not rise for it.
    let ask = device.room.ask_notes(2).unwrap();
    assert_eq!(
        (
            device.noted(&ask, &noting(&[&pinning, &gone]), 5),
            device.head().ceiling
        ),
        ((vec![KEPT, KEPT], None), None)
    );
}

#[test]
fn a_round_counts_the_answers_of_at_most_64_peers() {
    let Away {
        mut device, gone, ..
    } = away();
    // A hundred peers are there. Those a round counts have the numbers 0 to 63: for the answer of peer 64 the
    // ceiling does not rise, and for the same answer of peer 63 it does.
    let ask = device.room.ask_notes(100).unwrap();
    let mut ceiling_after = |from: u32| {
        device.noted(&ask, &noting(&[&gone]), from);
        device.head().ceiling
    };
    assert_eq!(
        (ROOM_ASK_PEERS, [ceiling_after(64), ceiling_after(63)]),
        (64, [None, Some(gone.note.at_ms - ROOM_LIVE_WINDOW_MS)])
    );
}

#[test]
fn the_ceiling_rises_for_a_note_that_was_believed_and_changed_nothing() {
    let Away {
        mut device,
        made,
        gone,
        ..
    } = away();
    let carol = who(3);
    // The device has a newer delete of line 2 already. A peer gives the older one. It is carol's and she may:
    // the judge believes it. It changes nothing, since the newer note holds, and the ceiling rises by it.
    let newer = delete(&carol, NOW - 5 * S, id(&made[&2]));
    device.note(&newer, &reads(&carol, RIGHT_DELETE), History, NOW);
    let ask = device.room.ask_notes(1).unwrap();
    assert_eq!(
        (
            device.noted(&ask, &noting(&[&gone]), 0).0,
            device.head().ceiling
        ),
        (
            vec![Outcome::Left(Why::Older)],
            Some(gone.note.at_ms - ROOM_LIVE_WINDOW_MS)
        )
    );
}

#[test]
fn an_answer_to_an_ask_that_is_not_of_the_round_is_taken_and_counted_for_nothing() {
    let Away {
        mut device,
        gone,
        pinning,
        ..
    } = away();
    // AN ASK OF AN EARLIER ROUND. Peer 0 answers the first round with the delete, and the ceiling rises by it. A
    // peer comes, and a round begins from there. Then the answer of peer 1 to the FIRST round's ask comes in,
    // late, with the pin note: the note is taken, and the ceiling does not rise by it.
    let first = device.room.ask_notes(2).unwrap();
    device.noted(&first, &noting(&[&gone]), 0);
    device.room.peer_came();
    let second = device.room.ask_notes(2);
    let late = (
        device.noted(&first, &noting(&[&pinning]), 1),
        device.head().ceiling,
    );
    // AN ASK FOR LINES over the very stretch of a round's ask is no ask of the round either.
    let mut other = away().device;
    let round = other.room.ask_notes(1).unwrap();
    let for_lines = RoomAsk { most: 10, ..round };
    let lines = (
        other.noted(&for_lines, &noting(&[&pinning, &gone]), 0),
        other.head().ceiling,
    );
    let rose = gone.note.at_ms - ROOM_LIVE_WINDOW_MS;
    assert_eq!(
        (second, late, lines),
        (
            Some(notes_ask(rose, LAST)),
            ((vec![KEPT], None), Some(rose)),
            ((vec![KEPT, KEPT], None), None)
        )
    );
}

#[test]
fn an_answer_is_not_counted_for_the_round_until_the_caller_knows_of_every_writer_in_it() {
    let Away {
        mut device, gone, ..
    } = away();
    let (mallory, carol) = (who(2), who(3));
    // The answer holds carol's delete and an older note of mallory, of whom the caller knows nothing yet. Were
    // the ceiling to rise by carol's note now, and the caller never to hand the answer in again, mallory's note
    // would lie under the ceiling and would not be asked for again.
    let older = made_up(&mallory, gone.note.at_ms - 600 * S, 0, true);
    let answer = noting(&[&gone, &older]);
    let ask = device.room.ask_notes(1).unwrap();
    let knows_carol = |author: Account, version: u32, at_ms: u64| {
        everyone(author, version, at_ms).filter(|_| author == carol.account)
    };
    let before = (
        device.answer_read(&ask, &answer, 0, knows_carol).0,
        device.head().ceiling,
    );
    // The caller reads of mallory and hands the answer in again: now it counts.
    let after = (device.noted(&ask, &answer, 0).0, device.head().ceiling);
    let unknown = Outcome::Left(Why::UnknownWriter);
    let seen = Outcome::Dropped(Dropped::Seen);
    assert_eq!(
        (before, after),
        (
            (vec![KEPT, unknown], None),
            (
                vec![seen, KEPT],
                Some(gone.note.at_ms - ROOM_LIVE_WINDOW_MS)
            )
        )
    );
}

#[test]
fn a_note_outside_what_was_asked_is_not_judged_and_raises_no_ceiling() {
    let mallory = who(2);
    let mut device = Device::new(8, false);
    let ask = device.room.ask_notes(1).unwrap();
    // A full answer, and so the peer is asked on under the lowest note it gave. It answers that with one note
    // dated a year from now, far above where the ask ends. The note was not asked for: nobody judges it, and the
    // ceiling rises by the newest note of the first answer, as if the second had been empty.
    let notes: Vec<RoomNote> = (1..=MAX_ANSWER_NOTES as u64)
        .map(|n| made_up(&mallory, NOW - n, 0, true))
        .collect();
    let full = RoomAnswer {
        notes,
        whole: false,
        ..nothing(false)
    };
    let more = device.noted(&ask, &full, 0).1.unwrap();
    let far = made_up(&mallory, NOW + 365 * 24 * 3600 * S, 0, true);
    assert_eq!(
        (
            device.noted(&more, &noting(&[&far]), 0),
            device.head().ceiling
        ),
        (
            (vec![Outcome::Left(Why::NotAsked)], None),
            Some(NOW - 1 - ROOM_LIVE_WINDOW_MS)
        )
    );
}

#[test]
fn a_note_dated_past_the_judges_window_ahead_is_refused_as_history_and_raises_no_ceiling() {
    type Became = ((Vec<Outcome>, Option<RoomAsk>), Option<u64>, Vec<u16>);
    let carol = who(3);
    let made = chain(5, &[]);
    // Carol may take lines back. A peer gives, in answer to a round's first ask (every time from the beginning
    // on is inside it), her delete of line 2 DATED AHEAD of the time the answer is handed in at. What became of
    // the note, where the ceiling is after (the peer is done), and what a page reads.
    let dated = |ahead: u64| -> Became {
        let mut device = Device::holding(16, false, &made, &[1, 2, 3, 4, 5]);
        let ask = device.room.ask_notes(1).unwrap();
        let gone = delete(&carol, NOW + ahead, id(&made[&2]));
        let took = device.noted(&ask, &noting(&[&gone]), 0);
        (took, device.head().ceiling, device.shown(NOW))
    };
    let refused: Became = (
        (vec![Outcome::Dropped(Dropped::OutOfTime)], None),
        None,
        vec![1, 2, 3, 4, 5],
    );
    // A YEAR AHEAD, and a millisecond past the judge's window: the judge refuses the note, as history too. It is
    // not believed, line 2 is read still, and no ceiling rises. AT THE WINDOW it is believed, and the ceiling is
    // the time handed in less the window, for it is capped by that time. So no ceiling stands above the time an
    // answer is taken at less the window.
    let capped = Some(NOW - ROOM_LIVE_WINDOW_MS);
    assert_eq!(
        [
            dated(365 * 24 * 3600 * S),
            dated(ROOM_LIVE_WINDOW_MS + 1),
            dated(ROOM_LIVE_WINDOW_MS)
        ],
        [
            refused.clone(),
            refused,
            ((vec![KEPT], None), capped, vec![1, 3, 4, 5])
        ]
    );
}

#[test]
fn the_ceiling_rises_no_higher_than_the_time_an_answer_is_taken_at_less_the_judges_window() {
    let carol = who(3);
    let made = chain(5, &[]);
    // Carol takes line 2 back, and a peer gives her note in answer to a round's first ask, taken at the time of
    // these tests; the peer is done. What became of the note, and where the ceiling is after, by the note's date.
    let ceiling = |at_ms: u64| {
        let mut device = Device::holding(16, false, &made, &[1, 2, 3, 4, 5]);
        let ask = device.room.ask_notes(1).unwrap();
        let gone = delete(&carol, at_ms, id(&made[&2]));
        let took = device.noted(&ask, &noting(&[&gone]), 0).0;
        (took, device.head().ceiling)
    };
    // DATED AHEAD, by the judge's window (the latest the judge believes) or by a millisecond: the note is
    // believed, and counts as dated at the time the answer is taken at. The ceiling is that time less the window,
    // under which a note of an honest writer may still be on its way: a clock that runs ahead puts it no higher.
    // Dated at that time, the same. DATED BEFORE IT, the ceiling is the note's time less the window.
    let capped = Some(NOW - ROOM_LIVE_WINDOW_MS);
    assert_eq!(
        [
            ceiling(NOW + ROOM_LIVE_WINDOW_MS),
            ceiling(NOW + 1),
            ceiling(NOW),
            ceiling(NOW - 1)
        ],
        [
            (vec![KEPT], capped),
            (vec![KEPT], capped),
            (vec![KEPT], capped),
            (vec![KEPT], Some(NOW - 1 - ROOM_LIVE_WINDOW_MS))
        ]
    );
}

#[test]
fn a_note_still_on_its_way_when_a_peer_answered_is_inside_what_the_next_round_asks() {
    let (alice, carol) = (who(1), who(3));
    let admin = reads(&carol, RIGHT_DELETE);
    let made = chain(5, &[]);
    let holding = || Device::holding(16, false, &made, &[1, 2, 3, 4, 5]);
    // Carol's clock runs ahead by the judge's window: her delete of line 2 is dated that much after the time of
    // these tests. Half a minute before that time alice took her own line 4 back. The first peer has carol's
    // note and not yet alice's, which is still on its way to it; the second peer has both.
    let ahead = delete(&carol, NOW + ROOM_LIVE_WINDOW_MS, id(&made[&2]));
    let late = own_delete(&alice, NOW - 30 * S, &made[&4]);
    let (mut first, mut second) = (holding(), holding());
    first.note(&ahead, &admin, History, NOW);
    second.note(&ahead, &admin, History, NOW);
    second.note(&late, &reads(&alice, 0), History, NOW);
    // The device that was away asks the first peer, and is done with it after one answer: carol's note is the
    // newest it gave. Then the second peer comes, and a round begins from the ceiling.
    let mut device = holding();
    let ask = device.room.ask_notes(1).unwrap();
    let asked = device.notes_of(&first, ask, 0).len();
    device.room.peer_came();
    let next = device.room.ask_notes(1).unwrap();
    let answer = second.room.answer(&next, 0, NOW, WAIT).unwrap();
    let took = device.noted(&next, &answer, 0);
    // THE CEILING IS THE DEVICE'S TIME LESS THE WINDOW, not the time of carol's note less the window: alice's
    // note is inside what is asked. The second peer gives it, after carol's, which the device has seen, and line
    // 4 is read no more.
    let seen = Outcome::Dropped(Dropped::Seen);
    assert_eq!(
        (asked, next, took, device.shown(NOW)),
        (
            1,
            notes_ask(NOW - ROOM_LIVE_WINDOW_MS, LAST),
            (vec![seen, KEPT], None),
            vec![1, 3, 5]
        )
    );
}

#[test]
fn a_ceiling_that_stands_above_where_a_later_answer_would_put_it_stays() {
    let Away {
        mut device,
        gone,
        pinning,
        ..
    } = away();
    // Two peers are asked. Peer 0 gives the pin note, the newer of the two, and is done: the ceiling rises by it.
    // Peer 1 gives only the delete, which is older, and is done too: by it the ceiling would stand lower. THE
    // CEILING NEVER MOVES BACK.
    let ask = device.room.ask_notes(2).unwrap();
    let rose = (
        device.noted(&ask, &noting(&[&pinning]), 0).0,
        device.head().ceiling,
    );
    let stays = (
        device.noted(&ask, &noting(&[&gone]), 1).0,
        device.head().ceiling,
    );
    let ceiling = Some(pinning.note.at_ms - ROOM_LIVE_WINDOW_MS);
    assert_eq!(
        (rose, stays),
        ((vec![KEPT], ceiling), (vec![KEPT], ceiling))
    );
}

#[test]
fn an_old_pin_given_again_changes_nothing_once_a_newer_one_is_held() {
    let carol = who(3);
    let admin = reads(&carol, RIGHT_PIN);
    let made = chain(3, &[]);
    let i = |n: u16| id(&made[&n]);
    let old = pin(&carol, NOW - 30 * S, Some(i(1)));
    let newer = pin(&carol, NOW - 20 * S, Some(i(2)));
    // A DEVICE THAT HOLDS THE NEWER PIN. A peer gives it the old one, which was true once: nothing changes.
    let mut holds = Device::holding(8, false, &made, &[1, 2, 3]);
    holds.note(&newer, &admin, History, NOW);
    let ask = holds.room.ask_notes(1).unwrap();
    let held = (holds.noted(&ask, &noting(&[&old]), 0).0, holds.pinned(NOW));
    // A DEVICE THAT WAS AWAY OVER BOTH. Of a peer that gives the old one alone it takes that. The newer one,
    // from any other peer asked, holds from then on; and the old one given again changes nothing.
    let mut back = Device::holding(8, false, &made, &[1, 2, 3]);
    let ask = back.room.ask_notes(2).unwrap();
    let mut gave = |note: &RoomNote, from: u32| {
        let took = back.noted(&ask, &noting(&[note]), from).0;
        (took, back.pinned(NOW))
    };
    let came = [gave(&old, 0), gave(&newer, 1), gave(&old, 0)];
    let (one, two) = (Some((i(1), Some(1))), Some((i(2), Some(2))));
    let older = vec![Outcome::Left(Why::Older)];
    assert_eq!(
        (held, came),
        (
            (older.clone(), two),
            [(vec![KEPT], one), (vec![KEPT], two), (older, two)]
        )
    );
}

#[test]
fn no_line_is_taken_for_the_stretch_of_an_ask_for_notes_alone_and_none_is_in_its_turn() {
    let (alice, carol) = (who(1), who(3));
    let by = reads(&alice, 0);
    let l = |n: u16| line(&alice, n, THEN + n as u64 * S, &[]);
    // A device whose floor is at line 9. Line 3 is pinned and came for its id: it stands apart, below the floor.
    let mut device = Device::new(8, false);
    device.line(&l(9), &by, History, NOW);
    let pinning = pin(&carol, NOW, Some(id(&l(3))));
    device.note(&pinning, &reads(&carol, RIGHT_PIN), Live, NOW);
    let wanted = device.ask(1).unwrap();
    let brings = RoomAnswer {
        lines: vec![l(3)],
        ..nothing(false)
    };
    device.answer(&wanted, &brings, 0);
    // A peer answers the ask for notes alone with two lines that stand where it reaches: line 3, which is held,
    // and line 5, which is not. Neither was asked for: line 5 is not taken, and the floor does not come down
    // to line 3.
    let ask = device.room.ask_notes(1).unwrap();
    let lines = RoomAnswer {
        lines: vec![l(3), l(5)],
        ..nothing(false)
    };
    let took = device.room.take_answer(&ask, &lines, 0, NOW, everyone);
    device.write(took.writes);
    assert_eq!(
        (took.lines, device.shown(NOW), device.head().floor),
        (
            vec![Outcome::Left(Why::NotAsked); 2],
            vec![3, 9],
            Some(key(&l(9)))
        )
    );
}

#[test]
fn of_an_answer_to_an_ask_for_notes_alone_only_the_notes_inside_its_stretch_are_taken() {
    let mallory = who(2);
    let at = THEN + 50 * S;
    // Three notes of one millisecond, in the order of their ids; one dated a second before, one a second after.
    let mut same: Vec<RoomNote> = (0..3).map(|n| made_up(&mallory, at, n, true)).collect();
    same.sort_by_key(place);
    let (before, after) = (
        made_up(&mallory, at - S, 0, true),
        made_up(&mallory, at + S, 0, true),
    );
    // THE STRETCH: from the time a second before on, and under the place of the middle one of the three. Dated
    // above it, and of its millisecond at its end or above: not asked for. Of that millisecond under its end,
    // and dated at the time it begins: taken.
    let ask = notes_ask(at - S, place(&same[1]));
    let answer = noting(&[&after, &same[2], &same[1], &same[0], &before]);
    let not_asked = Outcome::Left(Why::NotAsked);
    assert_eq!(
        Device::new(8, false).noted(&ask, &answer, 0).0,
        vec![not_asked, not_asked, not_asked, KEPT, KEPT]
    );
}

/// A peer that holds four lines and six delete notes, and the notes in the order of their places, the lowest
/// first: of lines 1 and 2, which it held, dated 0 and 2 seconds in; and of lines nobody wrote (marks), dated
/// 1 and 3 seconds in, and two of one millisecond, 4 seconds in.
fn kept_notes() -> (Device, Vec<RoomNote>) {
    let (mallory, carol) = (who(2), who(3));
    let made = chain(4, &[]);
    let mut peer = Device::holding(16, false, &made, &[1, 2, 3, 4]);
    let at = |seconds: u64| NOW - 60 * S + seconds * S;
    let mut pair = vec![
        made_up(&mallory, at(4), 0, true),
        made_up(&mallory, at(4), 1, true),
    ];
    pair.sort_by_key(place);
    let mut notes = vec![
        delete(&carol, at(0), id(&made[&1])),
        made_up(&mallory, at(1), 0, true),
        delete(&carol, at(2), id(&made[&2])),
        made_up(&mallory, at(3), 0, true),
    ];
    notes.extend(pair);
    for note in &notes {
        let by = everyone(note.note.author, note.note.author_version, note.note.at_ms).unwrap();
        peer.note(note, &by, History, NOW);
    }
    (peer, notes)
}

#[test]
fn an_ask_for_notes_alone_is_answered_newest_first_whatever_the_notes_are() {
    let (peer, notes) = kept_notes();
    // By their kind the two deletes of held lines would come before the four marks. They come by their places:
    // the newest first, and of the two of one millisecond the one with the larger id first.
    let newest_first: Vec<RoomNote> = notes.iter().rev().cloned().collect();
    let answer = peer.room.answer(&notes_ask(0, LAST), 0, NOW, WAIT);
    assert_eq!(
        (
            peer.count("gone"),
            peer.count("mark"),
            answer.map(|answer| answer.notes)
        ),
        (2, 4, Some(newest_first))
    );
}

#[test]
fn the_stretch_of_an_ask_for_notes_alone_is_from_a_time_on_and_under_a_place() {
    let (peer, notes) = kept_notes();
    let given = |after_ms: u64, before: &RoomNote| {
        let ask = notes_ask(after_ms, place(before));
        peer.room.answer(&ask, 0, NOW, WAIT).unwrap().notes
    };
    // UNDER A PLACE: under the larger of the two notes of one millisecond stand the smaller and all below it.
    // FROM A TIME ON: the note dated at that time is inside, and under the note next above it that is all.
    let under: Vec<RoomNote> = notes[..5].iter().rev().cloned().collect();
    assert_eq!(
        [given(0, &notes[5]), given(notes[2].note.at_ms, &notes[3])],
        [under, vec![notes[2].clone()]]
    );
}

// ------------------------------------------------ the lines written since

/// The ask for at most `most` of the lines that stand above this one.
fn above(newest: &RoomLine, most: u32) -> RoomAsk {
    asks(&[], Some((Some(key(newest)), LAST)), most)
}

impl Device {
    /// Asks `peer` for the lines written since, and then for whatever is left to ask, at most `most` lines an
    /// answer: how many lines a page reads after each answer. (No more than 50 answers.)
    fn catches_up(&mut self, peer: &Device, most: u32) -> Vec<usize> {
        let mut read = vec![];
        let mut next = self.room.ask_newer(1, most);
        while let Some(ask) = next.take().filter(|_| read.len() < 50) {
            let answer = peer.room.answer(&ask, 0, NOW, WAIT).unwrap();
            self.answer(&ask, &answer, 0);
            read.push(self.shown(NOW).len());
            next = self.room.ask(1, NOW, most);
        }
        read
    }
}

#[test]
fn a_device_that_was_away_over_three_lines_asks_once_for_what_stands_above_its_newest() {
    // Eight lines were written. The device was there for five of them, and nobody writes after the eighth.
    let made = chain(8, &[]);
    let all: Vec<u16> = (1..=8).collect();
    let peer = Device::holding(16, true, &made, &all);
    let mut device = Device::holding(16, false, &made, &all[..5]);
    // It asks ONCE, for what stands above line 5, its newest. The peer gives lines 8, 7 and 6: a page reads all
    // eight, and nothing is missing before any of them.
    let ask = above(&made[&5], 10);
    let asked = [device.room.ask_newer(1, 10), device.room.ask_newer(1, 10)];
    let answer = peer.room.answer(&ask, 0, NOW, WAIT).unwrap();
    let took = device.answer(&ask, &answer, 0);
    assert_eq!(
        (asked, took.1, device.shown(NOW), device.gaps(NOW)),
        ([Some(ask), None], vec![KEPT; 3], all, vec![])
    );
}

#[test]
fn a_device_that_was_away_over_300_lines_is_filled_down_to_what_it_held_gap_by_gap() {
    // 305 lines were written, each naming the one before it. The device was there for five of them, and nobody
    // writes after the last.
    let made = chain(305, &[]);
    let all: Vec<u16> = (1..=305).collect();
    let peer = Device::holding(512, true, &made, &all);
    let mut device = Device::holding(512, false, &made, &all[..5]);
    // The first answer gives the 64 newest. The lowest of them names a line the device does not hold: a gap,
    // which is asked down, 64 lines an answer, until line 6 has come. The last ask is for what lies below the
    // floor, and brings nothing. A page reads all 305, and nothing is missing before any of them.
    let read = device.catches_up(&peer, 64);
    assert_eq!(
        (read, device.shown(NOW), device.gaps(NOW)),
        (vec![69, 133, 197, 261, 305, 305], all, vec![])
    );
}

#[test]
fn when_a_peer_gives_none_of_the_lines_written_since_the_next_peer_that_comes_is_asked() {
    let made = chain(5, &[]);
    let mut device = Device::holding(16, false, &made, &[1, 2, 3, 4, 5]);
    let ask = above(&made[&5], 10);
    // The one peer there has nothing above line 5, or keeps it to itself: its answer is empty. The device reads
    // what it read, and does not ask again. When a peer comes that was not asked, it asks again.
    let first = device.room.ask_newer(1, 10);
    let took = device.answer(&ask, &nothing(false), 0);
    let again = device.room.ask_newer(1, 10);
    device.room.peer_came();
    let then = device.room.ask_newer(1, 10);
    assert_eq!(
        (first, took, device.shown(NOW), again, then),
        (
            Some(ask.clone()),
            (vec![], vec![]),
            vec![1, 2, 3, 4, 5],
            None,
            Some(ask)
        )
    );
}

#[test]
fn the_value_made_again_from_its_rows_asks_for_the_lines_written_since() {
    let made = chain(8, &[]);
    let all: Vec<u16> = (1..=8).collect();
    let peer = Device::holding(16, true, &made, &all);
    let mut device = Device::holding(16, false, &made, &all[..5]);
    // The device asked, and was closed before an answer came. That it asked is not written: the value made
    // again from its rows asks again, above the same line, and with the answer a page reads all eight.
    let ask = above(&made[&5], 10);
    let asked = device.room.ask_newer(1, 10);
    let mut again = Device {
        room: HeldRoom::from_rows(lobby(), device.stored()).unwrap(),
        store: device.store.clone(),
    };
    let asked_again = again.room.ask_newer(1, 10);
    let answer = peer.room.answer(&ask, 0, NOW, WAIT).unwrap();
    again.answer(&ask, &answer, 0);
    assert_eq!(
        (asked, asked_again, again.shown(NOW)),
        (Some(ask.clone()), Some(ask), all)
    );
}

#[test]
fn the_lines_written_since_are_not_asked_for_of_nobody_nor_by_a_value_that_holds_nothing() {
    let made = chain(5, &[]);
    let mut holds = Device::holding(16, false, &made, &[1, 2, 3, 4, 5]);
    let mut empty = Device::new(16, false);
    // A value that holds nothing has no newest slot: what it asks is everything, a first ask. With nobody to
    // ask, and for no lines (which would be an ask for notes alone), nothing is asked; and neither of the two
    // counts as having asked.
    let none = [
        empty.room.ask_newer(1, 10),
        holds.room.ask_newer(0, 10),
        holds.room.ask_newer(1, 0),
    ];
    assert_eq!(
        (none, empty.ask(1), holds.room.ask_newer(1, 10)),
        (
            [None, None, None],
            Some(asks(&[], Some(ALL), 10)),
            Some(above(&made[&5], 10))
        )
    );
}
