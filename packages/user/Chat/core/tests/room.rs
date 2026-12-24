//! A public room beyond its lines: the signed note that a message is taken
//! back or is the pinned one (`chat_core::clear`), what a device that
//! receives a line or a note believes of it, and what it knows of the
//! messages before the oldest it holds (`chat_core::room`).

mod common;
use chat_core::clear::{
    make_room_line, make_room_note, room_line_id, room_line_signed, room_note_id, ClearError,
};
use chat_core::keys::{verify_digest, PinnedKey};
use chat_core::room::{
    earlier, judge_line, judge_note, line_end, missing, Arrival, Asked, Before, Dropped, Earlier,
    Judged, Pinned, Rate, Reception, Room, Standing, RIGHT_DELETE, RIGHT_PIN,
};
use chat_core::schema::{self, Carrier, ChatWire};
use chat_core::wire::*;
use common::*;
use psibase_client_plugin::message::open_envelope;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

/// SHA-256 of a label's text and then the bytes.
fn under(label: &str, bytes: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(label.as_bytes());
    h.update(bytes);
    h.finalize().into()
}

const SALT: [u8; 16] = [7; 16];
/// The id of a line that no device here holds.
const MESSAGE: [u8; 16] = [9; 16];

fn note(by: &Who, what: RoomNoteWhat) -> RoomNote {
    make_room_note(&by.id, named("lobby"), by.account, by.version, 1000, what).unwrap()
}

/// "The line with this id is taken back", with nothing to show who wrote
/// that line.
fn takes_back(id: [u8; 16]) -> RoomNoteWhat {
    RoomNoteWhat::Delete(RoomDelete { id, signed: None })
}

/// The same of this line, with the 32 bytes its author signed.
fn takes_back_own(line: &RoomLine) -> RoomNoteWhat {
    RoomNoteWhat::Delete(RoomDelete {
        id: room_line_id(&line.line).unwrap(),
        signed: Some(room_line_signed(&line.line).unwrap()),
    })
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
    let delete = note(&alice, takes_back(MESSAGE));
    assert_eq!(
        delete.note,
        RoomNoteSigned {
            room: named("lobby").clone(),
            author: alice.account,
            author_version: 1,
            at_ms: 1000,
            what: RoomNoteWhat::Delete(RoomDelete {
                id: MESSAGE,
                signed: None
            }),
        }
    );
    assert_eq!(note_believed(&delete, &alice.pin()), Ok(()));
    // THE LABEL, spelled here as it is published: what is signed is SHA-256 of it and then the packed note.
    assert!(verify_digest(
        &alice.pin().sign,
        &under("psibase chat/1/room-note", &pack(&delete.note).unwrap()),
        &delete.sig
    ));
    // Each thing a note says goes through the envelope, clear, as a room's log will carry it.
    let shown = RoomNoteWhat::Delete(RoomDelete {
        id: MESSAGE,
        signed: Some([5; 32]),
    });
    for what in [
        takes_back(MESSAGE),
        shown.clone(),
        RoomNoteWhat::Pin(Some(MESSAGE)),
        RoomNoteWhat::Pin(None),
    ] {
        let note = note(&alice, what.clone());
        assert_eq!(note_believed(&note, &alice.pin()), Ok(()), "{what:?}");
        let packed = schema::pack(&ChatWire::RoomNote(note.clone())).unwrap();
        assert!(!open_envelope(&packed).unwrap().sealed);
        assert_eq!(
            schema::open(Carrier::Room, &packed),
            Ok((ChatWire::RoomNote(note), None)),
            "{what:?}"
        );
    }
    // Anything changed: the room, its time, the line it names, what it says of it; the 32 bytes it hands on,
    // given, taken away, or others; and, of a note that pins, that it pins. And nothing changed, but another's
    // signature under the author's name.
    let forged = signed_by_hand(&bob, delete.note.clone());
    let own = note(&alice, shown);
    let pin = note(&alice, RoomNoteWhat::Pin(Some(MESSAGE)));
    let changed: Vec<_> = [
        (
            &delete,
            (|n| n.note.room = named("other").clone()) as fn(&mut RoomNote),
        ),
        (&delete, |n| n.note.at_ms += 1),
        (&delete, |n| n.note.what = takes_back([8; 16])),
        (&delete, |n| n.note.what = RoomNoteWhat::Pin(Some(MESSAGE))),
        (&delete, |n| {
            n.note.what = RoomNoteWhat::Delete(RoomDelete {
                id: MESSAGE,
                signed: Some([5; 32]),
            })
        }),
        (&own, |n| n.note.what = takes_back(MESSAGE)),
        (&own, |n| {
            n.note.what = RoomNoteWhat::Delete(RoomDelete {
                id: MESSAGE,
                signed: Some([6; 32]),
            })
        }),
        (&pin, |n| n.note.what = RoomNoteWhat::Pin(None)),
    ]
    .into_iter()
    .map(|(of, change)| {
        let mut changed = of.clone();
        change(&mut changed);
        changed
    })
    .chain([forged])
    .map(|note| note_believed(&note, &alice.pin()))
    .collect();
    assert_eq!(changed, [unsigned(ClearError::BadSignature); 9]);
    // Another account's key; another version of the author's key row.
    assert_eq!(
        note_believed(&delete, &bob.pin()),
        unsigned(ClearError::WrongSender)
    );
    let mut later = alice.pin();
    later.version = 2;
    assert_eq!(
        note_believed(&delete, &later),
        unsigned(ClearError::WrongKeyVersion)
    );
    // A room's name is 3 to 32 bytes. No note is made of another; and one its author signed by hand is none.
    let make = |room: &str| {
        make_room_note(
            &alice.id,
            named(room),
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
            Ok(named("abc").clone()),
            Ok(named(&"r".repeat(MAX_ROOM_NAME)).clone()),
            Err(ClearError::Malformed)
        ]
    );
    let by_hand: Vec<_> = ["ab".to_string(), "r".repeat(MAX_ROOM_NAME + 1)]
        .into_iter()
        .map(|room| {
            let note = signed_by_hand(
                &alice,
                RoomNoteSigned {
                    room: named(&room).clone(),
                    ..delete.note.clone()
                },
            );
            note_believed(&note, &alice.pin())
        })
        .collect();
    assert_eq!(by_hand, [unsigned(ClearError::Malformed); 2]);
    // The largest note there is (a line taken back by its own author, with the 32 bytes): signed, packed on
    // its own, and whole through the room's carrier.
    let largest = make_room_note(
        &alice.id,
        named(&"r".repeat(MAX_ROOM_NAME)),
        alice.account,
        u32::MAX,
        u64::MAX,
        RoomNoteWhat::Delete(RoomDelete {
            id: MESSAGE,
            signed: Some([5; 32]),
        }),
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
            name: named(ROOM),
            admins_only: false,
            wait_ms: 0,
            timer: 0,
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
        named(ROOM),
        SALT,
        by.account,
        by.version,
        at_ms,
        0,
        "hello",
        None,
        &[],
    )
    .unwrap()
}

fn note_at(by: &Who, at_ms: u64, what: RoomNoteWhat) -> RoomNote {
    make_room_note(&by.id, named(ROOM), by.account, by.version, at_ms, what).unwrap()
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
        name: named("other"),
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
        Dropped::OutOfTime,
        Dropped::Ended,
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

// ------------------------------------------------------------ a line's end

/// A line of `by` written at `at_ms` that asks to end `expire` seconds on.
fn ending(by: &Who, at_ms: u64, expire: u32) -> RoomLine {
    make_room_line(
        &by.id,
        named(ROOM),
        SALT,
        by.account,
        by.version,
        at_ms,
        expire,
        "hello",
        None,
        &[],
    )
    .unwrap()
}

#[test]
fn a_line_ends_by_the_smallest_non_zero_of_the_rooms_timer_and_its_own() {
    let alice = who(1);
    let end = |timer: u32, expire: u32| line_end(&ending(&alice, NOW, expire).line, timer);
    // Neither: it does not end. One of the two: that one. Both: the smaller, whichever of the two it is.
    assert_eq!(
        [
            end(0, 0),
            end(60, 0),
            end(0, 30),
            end(60, 30),
            end(30, 60),
            end(30, 30),
        ],
        [
            None,
            Some(NOW + 60_000),
            Some(NOW + 30_000),
            Some(NOW + 30_000),
            Some(NOW + 30_000),
            Some(NOW + 30_000),
        ]
    );
    // The longest life there is, in whole; and from the latest time there is it does not wrap.
    let late = ending(&alice, u64::MAX - 5, u32::MAX).line;
    assert_eq!(
        [end(0, u32::MAX), line_end(&late, 0)],
        [Some(NOW + 4_294_967_295_000), Some(u64::MAX)]
    );
}

#[test]
fn a_line_at_or_past_its_end_is_dropped_live_and_as_history() {
    let alice = who(1);
    let key = alice.pin();
    // A room whose lines live a minute.
    let at = Reception {
        room: Room {
            timer: 60,
            ..reception(&key).room
        },
        ..reception(&key)
    };
    let ended = Judged::Dropped(Dropped::Ended);
    // Written a minute less a millisecond ago: taken. Written a minute ago: it is at its end.
    let (last, over) = (line(&alice, NOW - 59_999), line(&alice, NOW - 60_000));
    assert_eq!(
        [judge_line(&last, &at), judge_line(&over, &at)],
        [once(), ended]
    );
    // As history the same two, and the same two answers.
    assert_eq!(
        [
            judge_line(&last, &as_history(at)),
            judge_line(&over, &as_history(at))
        ],
        [Judged::Accepted(Rate::default()), ended]
    );
    // The line's own end, sooner than the room's. And one that asks for longer than the room allows is not
    // refused: it lives the room's time.
    assert_eq!(
        [
            judge_line(&ending(&alice, NOW - 4_999, 5), &at),
            judge_line(&ending(&alice, NOW - 5_000, 5), &at),
            judge_line(&ending(&alice, NOW - 59_999, 600), &at),
            judge_line(&ending(&alice, NOW - 60_000, 600), &at),
        ],
        [once(), ended, once(), ended]
    );
    // In a room with no timer the line's own end holds alone.
    let plain = reception(&key);
    assert_eq!(
        [
            judge_line(&ending(&alice, NOW - 4_999, 5), &plain),
            judge_line(&ending(&alice, NOW - 5_000, 5), &plain),
        ],
        [once(), ended]
    );
    // ITS PLACE AMONG THE REASONS: after the time, and before the rate. Live, older than the window and past
    // its end: out of time. At its end, from a writer whose rate is spent: ended, and it costs the writer
    // nothing.
    let old = line(&alice, NOW - ROOM_LIVE_WINDOW_MS - 1);
    let spent = Rate {
        clear_at_ms: NOW + ROOM_RATE_BURST * ROOM_RATE_EVERY_MS,
    };
    assert_eq!(
        [
            judge_line(&old, &at),
            judge_line(&over, &Reception { rate: spent, ..at })
        ],
        [Judged::Dropped(Dropped::OutOfTime), ended]
    );
    // A NOTE HAS NO END: a day old, in the room whose lines live a minute, it is taken as history.
    let delete = note_at(&alice, NOW - 86_400_000, takes_back_own(&last));
    assert_eq!(
        judge_note(&delete, &as_history(at)),
        Judged::Accepted(Rate::default())
    );
}

#[test]
fn a_rooms_name_is_3_to_32_bytes_and_packs_as_its_text() {
    let long = "r".repeat(MAX_ROOM_NAME);
    let longer = "r".repeat(MAX_ROOM_NAME + 1);
    // Off the wire it may be any text of up to 32 bytes: it says of itself whether it is a name.
    assert_eq!(
        [&"ab"[..], "abc", &long, &longer].map(|text| named(text).is_name()),
        [false, true, true, false]
    );
    // Made: only of what may be a name.
    let made = |text: &str| RoomName::new(text).map(|name| name.as_str().to_string());
    assert_eq!(
        [made("ab"), made("abc"), made(&long), made(&longer)],
        [None, Some("abc".to_string()), Some(long.clone()), None]
    );
    // It packs as its text does: the bytes of a line did not change with the type.
    assert_eq!(
        psio::to_pssz(named("lobby")),
        psio::to_pssz(&"lobby".to_string())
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
    // A line of Alice's and one of Bob's. The device holds neither: all it is handed is in the note.
    let (mine, theirs) = (line(&alice, NOW - 5), line(&bob, NOW - 5));
    let named = |line: &RoomLine| room_line_id(&line.line).unwrap();
    let handed = |line: &RoomLine| Some(room_line_signed(&line.line).unwrap());
    // Alice takes back: her own line, showing it; her own, showing nothing; Bob's line, with the 32 bytes of a
    // line of her own; Bob's line with its own 32 bytes.
    let own = note_at(&alice, NOW, takes_back_own(&mine));
    let bare = note_at(&alice, NOW, takes_back(named(&mine)));
    let crossed = note_at(
        &alice,
        NOW,
        RoomNoteWhat::Delete(RoomDelete {
            id: named(&theirs),
            signed: handed(&mine),
        }),
    );
    let anothers = note_at(&alice, NOW, takes_back_own(&theirs));
    let pin = note_at(&alice, NOW, RoomNoteWhat::Pin(Some(MESSAGE)));
    let unpin = note_at(&alice, NOW, RoomNoteWhat::Pin(None));
    let no = Judged::Dropped(Dropped::NoRight);
    for (what, note, at, judged) in [
        ("its own line, shown by what it signed", &own, at, once()),
        ("its own line, nothing shown, no right", &bare, at, no),
        (
            "another's line, with the 32 bytes of a line of its own",
            &crossed,
            at,
            no,
        ),
        (
            "another's line, with that line's 32 bytes",
            &anothers,
            at,
            no,
        ),
        (
            "another's, with the right to pin only",
            &anothers,
            with(RIGHT_PIN),
            no,
        ),
        (
            "another's, with the right to delete",
            &anothers,
            with(RIGHT_DELETE),
            once(),
        ),
        (
            "nothing shown, with the right to delete",
            &bare,
            with(RIGHT_DELETE),
            once(),
        ),
        (
            "32 bytes of another line, with the right to delete",
            &crossed,
            with(RIGHT_DELETE),
            once(),
        ),
        ("a pin, with no right", &pin, at, no),
        ("a pin by a moderator", &pin, with(MODERATOR), no),
        (
            "a pin, with the right to pin",
            &pin,
            with(RIGHT_PIN),
            once(),
        ),
        ("no pin, by a moderator", &unpin, with(MODERATOR), no),
        (
            "no pin, with the right to pin",
            &unpin,
            with(RIGHT_PIN | MODERATOR),
            once(),
        ),
    ] {
        assert_eq!(judge_note(note, &at), judged, "{what}");
        // As history its author must have the same right.
        let later = judge_note(note, &as_history(at));
        assert_eq!(later, kept(judged), "{what}, as history");
    }
}

#[test]
fn a_delete_takes_back_a_line_and_never_a_note() {
    let alice = who(1);
    let key = alice.pin();
    let at = reception(&key);
    // A note of Alice's own; and her delete that names that note's id and hands on what the note signed.
    let pinned = note_at(&alice, NOW - 5, RoomNoteWhat::Pin(Some(MESSAGE)));
    let of_a_note = note_at(
        &alice,
        NOW,
        RoomNoteWhat::Delete(RoomDelete {
            id: room_note_id(&pinned.note).unwrap(),
            signed: Some(under(
                "psibase chat/1/room-note",
                &pack(&pinned.note).unwrap(),
            )),
        }),
    );
    // The 32 bytes of a note show nobody to be the writer of a line: it is not believed of the note's author.
    assert_eq!(
        judge_note(&of_a_note, &at),
        Judged::Dropped(Dropped::NoRight)
    );
    // A holder of the right to delete names any id. (That such a delete changes nothing is for the part that
    // keeps a room.)
    let moderator = Reception {
        standing: Standing {
            rights: RIGHT_DELETE,
            ..member()
        },
        ..at
    };
    assert_eq!(judge_note(&of_a_note, &moderator), once());
}

#[test]
fn a_note_is_held_to_what_a_line_is_but_takes_back_a_line_where_only_administrators_write() {
    let (alice, bob) = (who(1), who(2));
    let (key, other) = (alice.pin(), bob.pin());
    let at = reception(&key);
    let good = line(&alice, NOW - 5);
    let delete = note_at(&alice, NOW, takes_back_own(&good));
    // Where only administrators write, a member takes back a line of its own.
    let quiet = Reception {
        room: Room {
            admins_only: true,
            ..at.room
        },
        ..at
    };
    assert_eq!(judge_note(&delete, &quiet), once());
    // Everything else a line is held to. First, what holds however it arrives.
    let mut changed = delete.clone();
    changed.note.what = takes_back(MESSAGE);
    let early = note_at(&alice, NOW - 1, takes_back_own(&good));
    let old = note_at(&alice, NOW - ROOM_LIVE_WINDOW_MS - 1, takes_back_own(&good));
    let ahead = note_at(&alice, NOW + ROOM_LIVE_WINDOW_MS + 1, takes_back_own(&good));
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
                    name: named("other"),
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
        assert_eq!(judge_note(note, &at), Judged::Dropped(why), "{what}");
        let later = judge_note(note, &as_history(at));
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
        assert_eq!(judge_note(note, &at), Judged::Dropped(why), "{what}");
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
            ),
            judge_note(
                &old,
                &Reception {
                    arrival: Arrival::History,
                    rate: spent,
                    ..at
                },
            ),
        ],
        [Judged::Accepted(spent), Judged::Accepted(spent)]
    );
}

fn pin_note(at_ms: u64, what: RoomNoteWhat) -> RoomNoteSigned {
    RoomNoteSigned {
        room: named(ROOM).clone(),
        author: 1001,
        author_version: 1,
        at_ms,
        what,
    }
}

fn id_of(note: &RoomNoteSigned) -> [u8; 16] {
    room_note_id(note).unwrap()
}

#[test]
fn the_newest_believed_pin_holds_in_whatever_order_they_come() {
    let (a, b, c) = ([1; 16], [2; 16], [3; 16]);
    let first = pin_note(1000, RoomNoteWhat::Pin(Some(a)));
    let later = pin_note(2000, RoomNoteWhat::Pin(Some(b)));
    let unpin = pin_note(3000, RoomNoteWhat::Pin(None));
    let delete = pin_note(9000, takes_back(a));
    let held = |note: &RoomNoteSigned, message: Option<[u8; 16]>| Pinned {
        at_ms: note.at_ms,
        note: id_of(note),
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
    // Two of one time: the one with the larger id holds. An id is computed, so which of the two has the larger
    // is found here.
    let twin = pin_note(2000, RoomNoteWhat::Pin(Some(c)));
    let (small, large, says) = if id_of(&later) < id_of(&twin) {
        (&later, &twin, c)
    } else {
        (&twin, &later, b)
    };
    // In every order of the three that pin, the same one holds at the end.
    let notes = [&first, small, large];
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
        assert_eq!(pin, held(large, Some(says)), "{order:?}");
    }
    // What has no room's name is no note and has no id (the judge accepts none such): it moves nothing, however
    // late its time.
    let nameless = RoomNoteSigned {
        room: named("ab").clone(),
        ..pin_note(9000, RoomNoteWhat::Pin(Some(c)))
    };
    let mut pin = Pinned::default();
    pin.take(&first);
    assert_eq!((pin.take(&nameless), pin), (false, held(&first, Some(a))));
}

// --------------------------------------------------------- the computed id

/// A line with something in every field.
fn full(by: &Who) -> RoomLineSigned {
    make_room_line(
        &by.id,
        named(ROOM),
        SALT,
        by.account,
        by.version,
        NOW,
        30,
        "hello",
        Some(MESSAGE),
        &[[1; 16], [2; 16]],
    )
    .unwrap()
    .line
}

#[test]
fn a_lines_id_is_another_when_any_one_thing_it_signs_is() {
    let alice = who(1);
    let line = full(&alice);
    // The line is what its maker was handed, the salt too.
    assert_eq!(
        line,
        RoomLineSigned {
            room: named(ROOM).clone(),
            salt: SALT,
            author: alice.account,
            author_version: alice.version,
            at_ms: NOW,
            expire: 30,
            text: "hello".into(),
            reply_to: Some(MESSAGE),
            after: vec![[1; 16], [2; 16]],
        }
    );
    let id = room_line_id(&line).unwrap();
    let with = |change: fn(&mut RoomLineSigned)| {
        let mut other = line.clone();
        change(&mut other);
        room_line_id(&other)
    };
    assert_ne!(
        with(|l| l.room = named("other").clone()),
        Ok(id),
        "the room"
    );
    assert_ne!(with(|l| l.salt[15] ^= 1), Ok(id), "the salt");
    assert_ne!(with(|l| l.author += 1), Ok(id), "the author");
    assert_ne!(with(|l| l.author_version += 1), Ok(id), "the version");
    assert_ne!(with(|l| l.at_ms += 1), Ok(id), "the time");
    assert_ne!(with(|l| l.expire += 1), Ok(id), "its own end");
    assert_ne!(with(|l| l.text.push('!')), Ok(id), "the text");
    assert_ne!(with(|l| l.reply_to = None), Ok(id), "what it answers");
    assert_ne!(with(|l| l.after.truncate(1)), Ok(id), "the earlier");
    // What is no line has no id: a room's name of two bytes, no text, one earlier message too many.
    assert_eq!(
        [
            with(|l| l.room = named("ab").clone()),
            with(|l| l.text.clear()),
            with(|l| l.after = vec![[1; 16]; MAX_ROOM_AFTER + 1]),
        ],
        [Err(ClearError::Malformed); 3]
    );
}

#[test]
fn a_notes_id_is_another_when_any_one_thing_it_signs_is() {
    let note = note_at(&who(1), NOW, RoomNoteWhat::Pin(Some(MESSAGE))).note;
    let id = room_note_id(&note).unwrap();
    let with = |change: fn(&mut RoomNoteSigned)| {
        let mut other = note.clone();
        change(&mut other);
        room_note_id(&other)
    };
    assert_ne!(
        with(|n| n.room = named("other").clone()),
        Ok(id),
        "the room"
    );
    assert_ne!(with(|n| n.author += 1), Ok(id), "the author");
    assert_ne!(with(|n| n.author_version += 1), Ok(id), "the version");
    assert_ne!(with(|n| n.at_ms += 1), Ok(id), "the time");
    assert_ne!(with(|n| n.what = RoomNoteWhat::Pin(None)), Ok(id), "what");
    // What has no room's name is no note and has no id.
    assert_eq!(
        with(|n| n.room = named("ab").clone()),
        Err(ClearError::Malformed)
    );
}

#[test]
fn a_copy_of_a_line_that_another_member_signs_is_another_line_and_shadows_nothing() {
    let (alice, mallory) = (who(1), who(3));
    let (key, hers) = (alice.pin(), mallory.pin());
    let good = line(&alice, NOW);
    // Mallory's copy: all of Alice's line, the salt too, under Mallory's name and key.
    let copy = make_room_line(
        &mallory.id,
        named(ROOM),
        good.line.salt,
        mallory.account,
        mallory.version,
        NOW,
        good.line.expire,
        &good.line.text,
        good.line.reply_to,
        &good.line.after,
    )
    .unwrap();
    // A device, and the ids of what it accepted. The copy reaches it first.
    let mut accepted = BTreeSet::new();
    let mut take = |line: &RoomLine, key: &PinnedKey| {
        let id = room_line_id(&line.line).unwrap();
        let judged = judge_line(
            line,
            &Reception {
                seen: accepted.contains(&id),
                ..reception(key)
            },
        );
        if judged.passed_on() {
            accepted.insert(id);
        }
        judged
    };
    // The copy is a line of Mallory's, taken as hers. Alice's own comes after it and is not seen: it is taken
    // too. Each of the two a second time is seen.
    let seen = Judged::Dropped(Dropped::Seen);
    assert_eq!(
        [
            take(&copy, &hers),
            take(&good, &key),
            take(&good, &key),
            take(&copy, &hers),
        ],
        [once(), once(), seen, seen]
    );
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
fn what_lies_before_the_oldest_held_message_is_one_of_five_states() {
    let wait = 15_000;
    let known = Before {
        missing: false,
        made_here: false,
        peers: 3,
        asked: None,
        not_kept: false,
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
        // NOT KEPT comes before every one of them: what the device's own bound dropped, no peer is asked for.
        let dropped = Before {
            not_kept: true,
            ..known
        };
        assert_eq!(earlier(&dropped, now_ms, wait), Earlier::NotKept, "{what}");
    }
}
