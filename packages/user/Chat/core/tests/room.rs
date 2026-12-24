//! A public room beyond its lines: the signed note that a message is taken
//! back or is the pinned one (`chat_core::clear`), what a device that
//! receives a line or a note believes of it, and what it knows of the
//! messages before the oldest it holds (`chat_core::room`).

mod common;
use chat_core::clear::{make_room_line, make_room_note, verify_room_note, ClearError};
use chat_core::keys::{verify_digest, PinnedKey};
use chat_core::room::{
    earlier, judge_line, judge_note, missing, Arrival, Asked, Before, Dropped, Earlier, Judged,
    Pinned, Rate, Reception, Room, Standing, RIGHT_DELETE, RIGHT_PIN,
};
use chat_core::schema::{self, Carrier, ChatWire};
use chat_core::wire::*;
use common::*;
use psibase_client_plugin::message::open_envelope;
use sha2::{Digest, Sha256};

/// SHA-256 of a label's text and then the bytes.
fn under(label: &str, bytes: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(label.as_bytes());
    h.update(bytes);
    h.finalize().into()
}

const NOTE: [u8; 16] = [7; 16];
const MESSAGE: [u8; 16] = [9; 16];

fn note(by: &Who, what: RoomNoteWhat) -> RoomNote {
    make_room_note(&by.id, "lobby", NOTE, by.account, by.version, 1000, what).unwrap()
}

/// A note as its author's key signs it, whatever it says: made by hand,
/// past what `make_room_note` makes.
fn signed_by_hand(by: &Who, note: RoomNoteSigned) -> RoomNote {
    let sig = by
        .id
        .sign_digest(&under("psibase chat/1/room-note", &psio::to_pssz(&note)));
    RoomNote { note, sig }
}

#[test]
fn a_room_note_is_clear_and_signed_by_its_author_under_a_label_of_its_own() {
    let (alice, bob) = (who(1), who(2));
    let delete = note(&alice, RoomNoteWhat::Delete(MESSAGE));
    assert_eq!(
        delete.note,
        RoomNoteSigned {
            room: "lobby".into(),
            id: NOTE,
            author: alice.account,
            author_version: 1,
            at_ms: 1000,
            what: RoomNoteWhat::Delete(MESSAGE),
        }
    );
    assert_eq!(verify_room_note(&delete, &alice.pin()), Ok(()));
    // THE LABEL, spelled here as it is published: what is signed is SHA-256 of it and then the packed note.
    assert!(verify_digest(
        &alice.pin().sign,
        &under("psibase chat/1/room-note", &pack(&delete.note).unwrap()),
        &delete.sig
    ));
    // Each thing a note says goes through the envelope, clear, as a room's log will carry it.
    for what in [
        RoomNoteWhat::Delete(MESSAGE),
        RoomNoteWhat::Pin(Some(MESSAGE)),
        RoomNoteWhat::Pin(None),
    ] {
        let note = note(&alice, what.clone());
        assert_eq!(verify_room_note(&note, &alice.pin()), Ok(()), "{what:?}");
        let packed = schema::pack(&ChatWire::RoomNote(note.clone())).unwrap();
        assert!(!open_envelope(&packed).unwrap().sealed);
        assert_eq!(
            schema::open(Carrier::Room, &packed),
            Ok((ChatWire::RoomNote(note), None)),
            "{what:?}"
        );
    }
    // Anything changed: the room, the note's own id, its time, the message it names, what it says of it; and, of
    // a note that pins, that it pins.
    let pin = note(&alice, RoomNoteWhat::Pin(Some(MESSAGE)));
    let changed: Vec<_> = [
        (
            &delete,
            (|n| n.note.room = "other".into()) as fn(&mut RoomNote),
        ),
        (&delete, |n| n.note.id[0] ^= 1),
        (&delete, |n| n.note.at_ms += 1),
        (&delete, |n| n.note.what = RoomNoteWhat::Delete([8; 16])),
        (&delete, |n| n.note.what = RoomNoteWhat::Pin(Some(MESSAGE))),
        (&pin, |n| n.note.what = RoomNoteWhat::Pin(None)),
    ]
    .into_iter()
    .map(|(of, change)| {
        let mut changed = of.clone();
        change(&mut changed);
        verify_room_note(&changed, &alice.pin())
    })
    .collect();
    assert_eq!(changed, [Err(ClearError::BadSignature); 6]);
    // Another account's key; another version of the author's key row; another's signature under the author's name.
    assert_eq!(
        verify_room_note(&delete, &bob.pin()),
        Err(ClearError::WrongSender)
    );
    let mut later = alice.pin();
    later.version = 2;
    assert_eq!(
        verify_room_note(&delete, &later),
        Err(ClearError::WrongKeyVersion)
    );
    let forged = signed_by_hand(&bob, delete.note.clone());
    assert_eq!(
        verify_room_note(&forged, &alice.pin()),
        Err(ClearError::BadSignature)
    );
    // A room's name is 3 to 32 bytes. No note is made of another; and one its author signed by hand is none.
    let make = |room: &str| {
        make_room_note(
            &alice.id,
            room,
            NOTE,
            alice.account,
            1,
            1000,
            RoomNoteWhat::Pin(None),
        )
        .map(|note| note.note.room)
    };
    assert_eq!(
        [
            make("ab"),
            make("abc"),
            make(&"r".repeat(MAX_ROOM_NAME)),
            make(&"r".repeat(MAX_ROOM_NAME + 1))
        ],
        [
            Err(ClearError::Malformed),
            Ok("abc".to_string()),
            Ok("r".repeat(MAX_ROOM_NAME)),
            Err(ClearError::Malformed)
        ]
    );
    let by_hand: Vec<_> = ["ab".to_string(), "r".repeat(MAX_ROOM_NAME + 1)]
        .into_iter()
        .map(|room| {
            let note = signed_by_hand(
                &alice,
                RoomNoteSigned {
                    room,
                    ..delete.note.clone()
                },
            );
            verify_room_note(&note, &alice.pin())
        })
        .collect();
    assert_eq!(by_hand, [Err(ClearError::Malformed); 2]);
    // The largest note there is: signed, packed on its own, and whole through the room's carrier.
    let largest = make_room_note(
        &alice.id,
        &"r".repeat(MAX_ROOM_NAME),
        NOTE,
        alice.account,
        u32::MAX,
        u64::MAX,
        RoomNoteWhat::Pin(Some(MESSAGE)),
    )
    .unwrap();
    assert_eq!(
        unpack::<RoomNote>(&pack(&largest).unwrap()),
        Ok(largest.clone())
    );
    let packed = schema::pack(&ChatWire::RoomNote(largest.clone())).unwrap();
    assert_eq!(
        schema::open(Carrier::Room, &packed),
        Ok((ChatWire::RoomNote(largest), None))
    );
}

// ------------------------------------------------- what a device believes

const ROOM: &str = "lobby";
const NOW: u64 = 1_700_000_000_000;
/// A moderator's rights, as the chain keeps them: delete, ban, invite. Not
/// pin.
const MODERATOR: u32 = 2 | 4 | 8;

fn member() -> Standing {
    Standing {
        member: true,
        joined_ms: 0,
        removed: false,
        rights: 0,
    }
}

/// What a device knows when something of a member's reaches it live, now,
/// in a room where everybody writes at once: with `key`, the writer's.
fn reception(key: &PinnedKey) -> Reception<'_> {
    Reception {
        room: Room {
            name: ROOM,
            admins_only: false,
            wait_ms: 0,
        },
        key,
        standing: member(),
        arrival: Arrival::Live,
        now_ms: NOW,
        seen: false,
        rate: Rate::default(),
    }
}

fn line(by: &Who, at_ms: u64) -> RoomLine {
    make_room_line(
        &by.id,
        ROOM,
        MESSAGE,
        by.account,
        by.version,
        at_ms,
        "hello",
        None,
        &[],
    )
    .unwrap()
}

fn note_at(by: &Who, at_ms: u64, what: RoomNoteWhat) -> RoomNote {
    make_room_note(&by.id, ROOM, NOTE, by.account, by.version, at_ms, what).unwrap()
}

/// The rate of a writer after one line at `NOW` and none before.
fn once() -> Judged {
    Judged::Accepted(Rate {
        clear_at_ms: NOW + ROOM_RATE_EVERY_MS,
    })
}

/// The same, for what comes later from a device that kept it.
fn as_history(at: Reception) -> Reception {
    Reception {
        arrival: Arrival::History,
        ..at
    }
}

/// What a verdict on a writer's first, written at `NOW`, is when it comes as
/// history: the same, but that no rate is counted.
fn kept(live: Judged) -> Judged {
    match live {
        Judged::Accepted(_) => Judged::Accepted(Rate::default()),
        dropped => dropped,
    }
}

#[test]
fn a_line_is_accepted_from_a_member_and_dropped_for_each_thing_that_is_not_so() {
    let (alice, bob) = (who(1), who(2));
    let (key, other) = (alice.pin(), bob.pin());
    let mut later = alice.pin();
    later.version = 2;
    let at = reception(&key);
    let good = line(&alice, NOW);
    assert_eq!(judge_line(&good, &at), once());
    let mut changed = good.clone();
    changed.line.text.push('!');
    let gone = Standing {
        removed: true,
        ..member()
    };
    let stranger = Standing {
        member: false,
        ..member()
    };
    let elsewhere = Room {
        name: "other",
        ..at.room
    };
    for (what, line, at, why) in [
        (
            "its id was seen",
            &good,
            Reception { seen: true, ..at },
            Dropped::Seen,
        ),
        (
            "another account's key",
            &good,
            Reception { key: &other, ..at },
            Dropped::Unsigned(ClearError::WrongSender),
        ),
        (
            "another version of the key row",
            &good,
            Reception { key: &later, ..at },
            Dropped::Unsigned(ClearError::WrongKeyVersion),
        ),
        (
            "changed after it was signed",
            &changed,
            at,
            Dropped::Unsigned(ClearError::BadSignature),
        ),
        (
            "signed for another room",
            &good,
            Reception {
                room: elsewhere,
                ..at
            },
            Dropped::OtherRoom,
        ),
        (
            "its author was removed",
            &good,
            Reception {
                standing: gone,
                ..at
            },
            Dropped::Removed,
        ),
        (
            "its author is no member",
            &good,
            Reception {
                standing: stranger,
                ..at
            },
            Dropped::NotMember,
        ),
    ] {
        let judged = judge_line(line, &at);
        assert_eq!(judged, Judged::Dropped(why), "{what}");
        // History skips the clock's earlier side and the rate, and nothing else.
        let later = judge_line(line, &as_history(at));
        assert_eq!(later, Judged::Dropped(why), "{what}, as history");
    }
}

#[test]
fn what_is_dropped_is_not_passed_on() {
    assert!(once().passed_on());
    let passed: Vec<Dropped> = [
        Dropped::Seen,
        Dropped::Unsigned(ClearError::BadSignature),
        Dropped::OtherRoom,
        Dropped::Removed,
        Dropped::NotMember,
        Dropped::Waiting,
        Dropped::AdminsOnly,
        Dropped::NoRight,
        Dropped::NotHeld,
        Dropped::OutOfTime,
        Dropped::TooFast,
    ]
    .into_iter()
    .filter(|why| Judged::Dropped(*why).passed_on())
    .collect();
    assert_eq!(passed, Vec::<Dropped>::new());
}

#[test]
fn a_line_written_sooner_after_joining_than_the_rooms_wait_is_dropped_by_its_own_time() {
    let alice = who(1);
    let key = alice.pin();
    let wait = 600_000;
    let joined = NOW - wait;
    let at = Reception {
        room: Room {
            wait_ms: wait,
            ..reception(&key).room
        },
        standing: Standing {
            joined_ms: joined,
            ..member()
        },
        ..reception(&key)
    };
    // Live: at the wait's end, and one millisecond before it.
    assert_eq!(judge_line(&line(&alice, joined + wait), &at), once());
    assert_eq!(
        judge_line(&line(&alice, joined + wait - 1), &at),
        Judged::Dropped(Dropped::Waiting)
    );
    // As history, a day on: the same two lines, the same two answers. The line's time decides, not the reader's.
    let later = Reception {
        arrival: Arrival::History,
        now_ms: NOW + 86_400_000,
        ..at
    };
    assert_eq!(
        [
            judge_line(&line(&alice, joined + wait), &later),
            judge_line(&line(&alice, joined + wait - 1), &later)
        ],
        [
            Judged::Accepted(Rate::default()),
            Judged::Dropped(Dropped::Waiting)
        ]
    );
}

#[test]
fn where_only_administrators_write_a_members_line_is_dropped() {
    let alice = who(1);
    let key = alice.pin();
    let good = line(&alice, NOW);
    let at = Reception {
        room: Room {
            admins_only: true,
            ..reception(&key).room
        },
        ..reception(&key)
    };
    // As it is written, and as history.
    assert_eq!(
        [judge_line(&good, &at), judge_line(&good, &as_history(at))],
        [Judged::Dropped(Dropped::AdminsOnly); 2]
    );
    // Any right makes an administrator.
    let judged = [RIGHT_PIN, RIGHT_DELETE, MODERATOR, 1, 1 << 31].map(|rights| {
        let admin = Reception {
            standing: Standing { rights, ..member() },
            ..at
        };
        judge_line(&good, &admin)
    });
    assert_eq!(judged, [once(); 5]);
}

#[test]
fn a_live_line_is_held_to_the_receivers_clock_and_history_to_its_later_side_only() {
    let alice = who(1);
    let key = alice.pin();
    let live = reception(&key);
    let window = ROOM_LIVE_WINDOW_MS;
    assert_eq!(window, 120_000);
    let judged = |at_ms: u64, at: &Reception| judge_line(&line(&alice, at_ms), at);
    assert_eq!(
        [
            judged(NOW - window - 1, &live),
            judged(NOW - window, &live),
            judged(NOW + window, &live),
            judged(NOW + window + 1, &live),
        ],
        [
            Judged::Dropped(Dropped::OutOfTime),
            once(),
            once(),
            Judged::Dropped(Dropped::OutOfTime),
        ]
    );
    // HISTORY: a year old is taken, and the writer's rate is as it was; dated ahead of the clock and the window
    // it is dropped all the same.
    let rate = Rate {
        clear_at_ms: NOW + 5000,
    };
    let history = Reception {
        arrival: Arrival::History,
        rate,
        ..live
    };
    assert_eq!(
        [
            judged(NOW - 365 * 86_400_000, &history),
            judged(NOW + window, &history),
            judged(NOW + window + 1, &history),
        ],
        [
            Judged::Accepted(rate),
            Judged::Accepted(rate),
            Judged::Dropped(Dropped::OutOfTime),
        ]
    );
}

/// What a writer's lines, one at each of `times` (the receiver's clock; the
/// line dated then), come to: for each, whether it was accepted. The rate
/// goes from one to the next as a device keeps it.
fn run(by: &Who, start: Rate, times: &[u64]) -> (Vec<bool>, Rate) {
    let key = by.pin();
    let mut rate = start;
    let taken = times
        .iter()
        .map(|&now_ms| {
            let at = Reception {
                now_ms,
                rate,
                ..reception(&key)
            };
            match judge_line(&line(by, now_ms), &at) {
                Judged::Accepted(next) => {
                    rate = next;
                    true
                }
                Judged::Dropped(why) => {
                    assert_eq!(why, Dropped::TooFast);
                    false
                }
            }
        })
        .collect();
    (taken, rate)
}

#[test]
fn a_writer_has_ten_lines_at_once_and_then_one_a_second() {
    assert_eq!((ROOM_RATE_BURST, ROOM_RATE_EVERY_MS), (10, 1000));
    let alice = who(1);
    // Twelve at one moment: ten are taken. Then one each second, and not a
    // millisecond sooner; what was dropped cost nothing. Left alone for an
    // hour, it has ten at once again, and no more.
    let again = NOW + 3_600_000;
    let times = [
        vec![NOW; 12],
        vec![NOW + 999, NOW + 1000, NOW + 1000, NOW + 1999, NOW + 2000],
        vec![again; 11],
    ]
    .concat();
    let (taken, rate) = run(&alice, Rate::default(), &times);
    let as_said = [
        vec![true; 10],
        vec![false; 2],
        vec![false, true, false, false, true],
        vec![true; 10],
        vec![false],
    ]
    .concat();
    assert_eq!(taken, as_said);
    // A line that comes as history is taken whatever the rate, and does not count in it.
    let key = alice.pin();
    let history = Reception {
        arrival: Arrival::History,
        now_ms: again,
        rate,
        ..reception(&key)
    };
    assert_eq!(
        judge_line(&line(&alice, again), &history),
        Judged::Accepted(rate)
    );
}

#[test]
fn a_note_is_believed_of_an_author_who_may_say_it() {
    // The rights, as the chain keeps an administrator's.
    assert_eq!((RIGHT_DELETE, RIGHT_PIN), (2, 16));
    let (alice, bob) = (who(1), who(2));
    let key = alice.pin();
    let at = reception(&key);
    let with = |rights: u32| Reception {
        standing: Standing { rights, ..member() },
        ..at
    };
    let delete = note_at(&alice, NOW, RoomNoteWhat::Delete(MESSAGE));
    let pin = note_at(&alice, NOW, RoomNoteWhat::Pin(Some(MESSAGE)));
    let unpin = note_at(&alice, NOW, RoomNoteWhat::Pin(None));
    let (mine, theirs) = (Some(alice.account), Some(bob.account));
    let no = Judged::Dropped(Dropped::NoRight);
    for (what, note, at, wrote, judged) in [
        ("its own message", &delete, at, mine, once()),
        ("another's, with no right", &delete, at, theirs, no),
        (
            "another's, with the right to pin only",
            &delete,
            with(RIGHT_PIN),
            theirs,
            no,
        ),
        (
            "another's, with the right to delete",
            &delete,
            with(RIGHT_DELETE),
            theirs,
            once(),
        ),
        (
            "one not held, with the right to delete",
            &delete,
            with(RIGHT_DELETE),
            None,
            once(),
        ),
        (
            "one not held, with no right",
            &delete,
            at,
            None,
            Judged::Dropped(Dropped::NotHeld),
        ),
        ("a pin, with no right", &pin, at, mine, no),
        ("a pin by a moderator", &pin, with(MODERATOR), mine, no),
        (
            "a pin, with the right to pin",
            &pin,
            with(RIGHT_PIN),
            theirs,
            once(),
        ),
        ("a pin of one not held", &pin, with(RIGHT_PIN), None, once()),
        ("no pin, by a moderator", &unpin, with(MODERATOR), None, no),
        (
            "no pin, with the right to pin",
            &unpin,
            with(RIGHT_PIN | MODERATOR),
            None,
            once(),
        ),
    ] {
        assert_eq!(judge_note(note, &at, wrote), judged, "{what}");
        // As history its author must have the same right.
        let later = judge_note(note, &as_history(at), wrote);
        assert_eq!(later, kept(judged), "{what}, as history");
    }
}

#[test]
fn a_note_is_held_to_what_a_line_is_but_takes_back_a_line_where_only_administrators_write() {
    let (alice, bob) = (who(1), who(2));
    let (key, other) = (alice.pin(), bob.pin());
    let at = reception(&key);
    let delete = note_at(&alice, NOW, RoomNoteWhat::Delete(MESSAGE));
    let mine = Some(alice.account);
    // Where only administrators write, a member takes back a line of its own.
    let quiet = Reception {
        room: Room {
            admins_only: true,
            ..at.room
        },
        ..at
    };
    assert_eq!(judge_note(&delete, &quiet, mine), once());
    // Everything else a line is held to. First, what holds however it arrives.
    let mut changed = delete.clone();
    changed.note.what = RoomNoteWhat::Delete(NOTE);
    let early = note_at(&alice, NOW - 1, RoomNoteWhat::Delete(MESSAGE));
    let old = note_at(
        &alice,
        NOW - ROOM_LIVE_WINDOW_MS - 1,
        RoomNoteWhat::Delete(MESSAGE),
    );
    let ahead = note_at(
        &alice,
        NOW + ROOM_LIVE_WINDOW_MS + 1,
        RoomNoteWhat::Delete(MESSAGE),
    );
    let spent = Rate {
        clear_at_ms: NOW + ROOM_RATE_BURST * ROOM_RATE_EVERY_MS,
    };
    for (what, note, at, why) in [
        (
            "its id was seen",
            &delete,
            Reception { seen: true, ..at },
            Dropped::Seen,
        ),
        (
            "another account's key",
            &delete,
            Reception { key: &other, ..at },
            Dropped::Unsigned(ClearError::WrongSender),
        ),
        (
            "changed after it was signed",
            &changed,
            at,
            Dropped::Unsigned(ClearError::BadSignature),
        ),
        (
            "signed for another room",
            &delete,
            Reception {
                room: Room {
                    name: "other",
                    ..at.room
                },
                ..at
            },
            Dropped::OtherRoom,
        ),
        (
            "its author was removed",
            &delete,
            Reception {
                standing: Standing {
                    removed: true,
                    ..member()
                },
                ..at
            },
            Dropped::Removed,
        ),
        (
            "its author is no member",
            &delete,
            Reception {
                standing: Standing {
                    member: false,
                    ..member()
                },
                ..at
            },
            Dropped::NotMember,
        ),
        (
            "written within the room's wait",
            &early,
            Reception {
                standing: Standing {
                    joined_ms: NOW - 1000,
                    ..member()
                },
                room: Room {
                    wait_ms: 1000,
                    ..at.room
                },
                ..at
            },
            Dropped::Waiting,
        ),
    ] {
        assert_eq!(judge_note(note, &at, mine), Judged::Dropped(why), "{what}");
        let later = judge_note(note, &as_history(at), mine);
        assert_eq!(later, Judged::Dropped(why), "{what}, as history");
    }
    // Then the clock and the rate, by the way it arrives.
    for (what, note, at, why) in [
        ("older than the window, live", &old, at, Dropped::OutOfTime),
        (
            "ahead of the window, as history",
            &ahead,
            as_history(at),
            Dropped::OutOfTime,
        ),
        (
            "faster than its writer's rate",
            &delete,
            Reception { rate: spent, ..at },
            Dropped::TooFast,
        ),
    ] {
        assert_eq!(judge_note(note, &at, mine), Judged::Dropped(why), "{what}");
    }
    // A note counts in its writer's one rate, as a line does; and as history it is taken whatever the rate.
    assert_eq!(
        [
            judge_note(
                &delete,
                &Reception {
                    rate: Rate {
                        clear_at_ms: spent.clear_at_ms - 1000
                    },
                    ..at
                },
                mine
            ),
            judge_note(
                &old,
                &Reception {
                    arrival: Arrival::History,
                    rate: spent,
                    ..at
                },
                mine
            ),
        ],
        [Judged::Accepted(spent), Judged::Accepted(spent)]
    );
}

fn pin_note(id: u8, at_ms: u64, what: RoomNoteWhat) -> RoomNoteSigned {
    RoomNoteSigned {
        room: ROOM.into(),
        id: [id; 16],
        author: 1001,
        author_version: 1,
        at_ms,
        what,
    }
}

#[test]
fn the_newest_believed_pin_holds_in_whatever_order_they_come() {
    let (a, b, c) = ([1; 16], [2; 16], [3; 16]);
    let first = pin_note(5, 1000, RoomNoteWhat::Pin(Some(a)));
    let later = pin_note(4, 2000, RoomNoteWhat::Pin(Some(b)));
    let twin = pin_note(6, 2000, RoomNoteWhat::Pin(Some(c)));
    let unpin = pin_note(1, 3000, RoomNoteWhat::Pin(None));
    let delete = pin_note(9, 9000, RoomNoteWhat::Delete(a));
    let held = |note: &RoomNoteSigned, message: Option<[u8; 16]>| Pinned {
        at_ms: note.at_ms,
        note: note.id,
        message,
    };
    let mut pin = Pinned::default();
    let mut step = |note: &RoomNoteSigned| (pin.take(note), pin);
    assert_eq!(
        [
            step(&first),
            step(&first),
            step(&later),
            step(&first),
            step(&delete),
            step(&unpin),
            step(&later),
        ],
        [
            (true, held(&first, Some(a))),
            (false, held(&first, Some(a))),
            (true, held(&later, Some(b))),
            (false, held(&later, Some(b))),
            (false, held(&later, Some(b))),
            (true, held(&unpin, None)),
            (false, held(&unpin, None)),
        ]
    );
    // In every order of the three that pin, the same one holds at the end:
    // the later, and of the two of one time the one with the larger id.
    let notes = [&first, &later, &twin];
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let mut pin = Pinned::default();
        for n in order {
            pin.take(notes[n]);
        }
        assert_eq!(pin, held(&twin, Some(c)), "{order:?}");
    }
}

// ------------------------------------------------------- earlier messages

#[test]
fn the_messages_held_lines_name_and_the_device_does_not_hold_are_missing() {
    type Id = [u8; 16];
    let [a, b, c, d, e, f, g, h]: [Id; 8] = [1, 2, 3, 4, 5, 6, 7, 8].map(|n| [n; 16]);
    let said =
        |held: &[(Id, Vec<Id>)]| missing(held.iter().map(|(id, after)| (id, after.as_slice())));
    // Nothing held; and one line that names nothing.
    assert_eq!(
        [said(&[]), said(&[(a, vec![])])],
        [Vec::<Id>::new(), vec![]]
    );
    // F names E, B and A; G names B, D and F; H names G, F and C. A, F and G are held: E, D and C, each named
    // at another place of a line, are missing, and B, which two lines name, once. In the order of their ids.
    let mut held = [
        (a, vec![]),
        (f, vec![e, b, a]),
        (g, vec![b, d, f]),
        (h, vec![g, f, c]),
    ];
    assert_eq!(said(&held), [b, c, d, e]);
    // In whatever order the lines are handed: a line named before it is met is held all the same.
    held.reverse();
    assert_eq!(said(&held), [b, c, d, e]);
}

#[test]
fn what_lies_before_the_oldest_held_message_is_one_of_four_states() {
    let wait = 15_000;
    let known = Before {
        missing: false,
        made_here: false,
        peers: 3,
        asked: None,
    };
    let lacking = Before {
        missing: true,
        ..known
    };
    // A request to three peers, made now: how many gave messages, had none to give, said nothing is earlier.
    let asked = |known: Before, gave: u32, empty: u32, start: u32| Before {
        asked: Some(Asked {
            at_ms: NOW,
            peers: 3,
            gave,
            empty,
            start,
        }),
        ..known
    };
    let nobody = Before { peers: 0, ..known };
    let maker = Before {
        made_here: true,
        ..known
    };
    for (what, known, now_ms, state) in [
        // Nothing asked yet.
        ("peers there are", known, NOW, Earlier::More),
        ("no peer", nobody, NOW, Earlier::None),
        (
            "no peer, and a named message is missing",
            Before {
                peers: 0,
                ..lacking
            },
            NOW,
            Earlier::None,
        ),
        ("this device made the room", maker, NOW, Earlier::Start),
        (
            "it made the room and there is no peer",
            Before { peers: 0, ..maker },
            NOW,
            Earlier::Start,
        ),
        (
            "it made the room, but a named message is missing",
            Before {
                missing: true,
                ..maker
            },
            NOW,
            Earlier::More,
        ),
        (
            "a request to nobody is no request",
            Before {
                asked: Some(Asked {
                    at_ms: NOW,
                    peers: 0,
                    gave: 0,
                    empty: 0,
                    start: 0,
                }),
                ..known
            },
            NOW,
            Earlier::More,
        ),
        // A request is open: until every peer asked answered, or the wait ran out.
        (
            "nobody answered yet",
            asked(known, 0, 0, 0),
            NOW,
            Earlier::Arriving,
        ),
        (
            "two of three answered, a millisecond before the wait's end",
            asked(known, 0, 1, 1),
            NOW + wait - 1,
            Earlier::Arriving,
        ),
        (
            "one gave messages, the others have not answered",
            asked(known, 1, 0, 0),
            NOW + 1,
            Earlier::Arriving,
        ),
        (
            "the clock went back since it was made",
            asked(known, 0, 0, 0),
            NOW - 2 * wait,
            Earlier::Arriving,
        ),
        // It is over.
        (
            "the wait ran out with no answer",
            asked(known, 0, 0, 0),
            NOW + wait,
            Earlier::None,
        ),
        (
            "every peer asked had none to give",
            asked(known, 0, 3, 0),
            NOW + 1,
            Earlier::None,
        ),
        (
            "more answers than peers were asked",
            asked(known, 0, 4, 0),
            NOW + 1,
            Earlier::None,
        ),
        (
            "all answered, and one gave messages",
            asked(known, 1, 2, 0),
            NOW + 1,
            Earlier::More,
        ),
        (
            "one gave messages, and the wait ran out",
            asked(lacking, 1, 0, 0),
            NOW + wait,
            Earlier::More,
        ),
        (
            "one gave messages and one says nothing is earlier",
            asked(known, 1, 1, 1),
            NOW + 1,
            Earlier::More,
        ),
        (
            "one says nothing is earlier, the others had none",
            asked(known, 0, 2, 1),
            NOW + 1,
            Earlier::Start,
        ),
        (
            "one says so, and the wait ran out on the others",
            asked(known, 0, 0, 1),
            NOW + wait,
            Earlier::Start,
        ),
        (
            "the peers asked are gone, their answers stand",
            Before {
                peers: 0,
                ..asked(known, 0, 2, 1)
            },
            NOW + 1,
            Earlier::Start,
        ),
        // START IS NEVER SAID WHILE A NAMED MESSAGE IS MISSING.
        (
            "one says nothing is earlier, but a named message is missing",
            asked(lacking, 0, 2, 1),
            NOW + 1,
            Earlier::None,
        ),
        (
            "every one says so, but a named message is missing",
            asked(lacking, 0, 0, 3),
            NOW + 1,
            Earlier::None,
        ),
    ] {
        assert_eq!(earlier(&known, now_ms, wait), state, "{what}");
    }
}
