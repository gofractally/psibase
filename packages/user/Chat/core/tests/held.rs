//! The room a device keeps (`chat_core::held`): what is taken and what is
//! passed on, the bound and the edge, lines taken back and deletes that
//! come before their lines, the pin, the end, what a page reads, and that
//! the value made again from its rows is the value.

mod common;
use chat_core::clear::{
    make_room_line, make_room_note, room_line_id, room_line_id_of, room_line_signed, room_note_id,
    ClearError,
};
use chat_core::held::{HeldRoom, Outcome, Shown, Why, Writer, Writes};
use chat_core::room::{Arrival, Dropped, Earlier, Standing, RIGHT_DELETE, RIGHT_PIN};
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
