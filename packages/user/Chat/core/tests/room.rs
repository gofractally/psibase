//! A public room beyond its lines: the signed note that a message is taken
//! back or is the pinned one (`chat_core::clear`).

mod common;
use chat_core::clear::{make_room_note, verify_room_note, ClearError};
use chat_core::keys::{digest, verify_digest};
use chat_core::schema::{self, Carrier, ChatWire};
use chat_core::wire::*;
use common::*;
use psibase_client_plugin::message::open_envelope;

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
        .sign_digest(&digest(b"psibase chat/1/room-note", &psio::to_pssz(&note)));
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
        &digest(b"psibase chat/1/room-note", &pack(&delete.note).unwrap()),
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
