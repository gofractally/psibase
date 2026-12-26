//! The labels of chat-core's digests (`chat_core::label`). No label begins
//! another. And every digest of the crate is over its OWN label: for each
//! a known answer, computed here with SHA-256 and the label's text as this
//! file writes it, so a digest that takes another label, of the table or
//! not, is red. (A make and its verify share one digest: that the two
//! agree says nothing of the label.) Last, what has no label keeps its
//! bytes.

mod common;
use chat_core::clear::{
    make_knock, make_room_line, make_room_note, make_welcome, room_line_id, room_line_id_of,
    room_line_signed, room_note_id,
};
use chat_core::conv;
use chat_core::group::{op_hash, sign_op};
use chat_core::hello::{make_call_bind, make_hello, make_proof};
use chat_core::keys::verify_digest;
use chat_core::label::Label;
use chat_core::parts::part_id;
use chat_core::seal::seal;
use chat_core::state::{entry_digest, StateMap};
use chat_core::store::seal_row;
use chat_core::wire::*;
use common::*;
use hkdf::Hkdf;
use sha2::{Digest, Sha256};

/// SHA-256 of a label's text and then the bytes.
fn under(label: &str, bytes: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(label.as_bytes());
    h.update(bytes);
    h.finalize().into()
}

fn first16(hash: [u8; 32]) -> [u8; 16] {
    hash[..16].try_into().unwrap()
}

/// Whether `sig` is `by`'s over these bytes under this label.
fn signed(by: &Who, label: &str, bytes: &[u8], sig: &[u8; 64]) -> bool {
    verify_digest(&by.pin().sign, &under(label, bytes), sig)
}

#[test]
fn no_label_begins_another() {
    for (i, a) in Label::ALL.iter().enumerate() {
        for (j, b) in Label::ALL.iter().enumerate() {
            assert!(
                i == j || !b.bytes().starts_with(a.bytes()),
                "{a:?} begins {b:?}"
            );
        }
    }
}

// ------------------------------------------------- each under its own label

fn hello(by: &Who, n: u8) -> SignedHello {
    make_hello(
        &by.id,
        by.account,
        by.version,
        [n; 16],
        [n; 32],
        [n + 1; 32],
        [n + 2; 32],
    )
}

#[test]
fn a_hello_is_signed_under_the_hello_label() {
    let alice = who(1);
    let said = hello(&alice, 10);
    assert!(signed(
        &alice,
        "psibase chat/1/hello",
        &pack(&said.hello).unwrap(),
        &said.sig
    ));
}

#[test]
fn a_proof_is_signed_under_the_proof_label() {
    let (alice, bob) = (who(1), who(2));
    let (mine, theirs) = (hello(&alice, 10).hello, hello(&bob, 20).hello);
    let proof = make_proof(&alice.id, &mine, &theirs);
    let transcript = Transcript {
        signer: mine,
        peer: theirs,
    };
    assert!(signed(
        &alice,
        "psibase chat/1/proof",
        &pack(&transcript).unwrap(),
        &proof.sig
    ));
}

#[test]
fn a_call_bind_is_signed_under_the_callbind_label() {
    let alice = who(1);
    let bind = make_call_bind(
        &alice.id,
        alice.account,
        alice.version,
        [3; 16],
        [4; 32],
        [5; 32],
    );
    let said = CallBindSigned {
        account: alice.account,
        version: alice.version,
        call: bind.call,
        fp_local: bind.fp_local,
        fp_remote: bind.fp_remote,
    };
    assert!(signed(
        &alice,
        "psibase chat/1/callbind",
        &pack(&said).unwrap(),
        &bind.sig
    ));
}

#[test]
fn a_groups_operation_is_signed_under_the_op_label() {
    let alice = who(1);
    let op = sign_op(&alice.id, Op::default(), alice.account, alice.version);
    let mut unsigned = op.clone();
    unsigned.sig = [0; 64];
    assert!(signed(
        &alice,
        "psibase chat/1/op",
        &pack(&unsigned).unwrap(),
        &op.sig
    ));
}

fn sealed_by(alice: &Who, bob: &Who) -> (Message, Sealed) {
    let message = text(conv::dm(alice.account, bob.account), 1, "hello");
    let sealed = seal(
        &alice.id,
        alice.account,
        alice.version,
        &[bob.pin()],
        &message,
        &rnd(1),
    )
    .unwrap();
    (message, sealed)
}

#[test]
fn a_sealed_message_is_signed_under_the_sealed_label() {
    let (alice, bob) = (who(1), who(2));
    let (_, sealed) = sealed_by(&alice, &bob);
    let mut unsigned = sealed.clone();
    unsigned.sig = [0; 64];
    assert!(signed(
        &alice,
        "psibase chat/1/sealed",
        &pack(&unsigned).unwrap(),
        &sealed.sig
    ));
}

#[test]
fn a_sealed_messages_nonce_is_drawn_under_the_seal_random_label() {
    let (alice, bob) = (who(1), who(2));
    let (message, sealed) = sealed_by(&alice, &bob);
    let salt = under("psibase chat/1/seal-random", &pack(&message).unwrap());
    let mut nonce = [0u8; 12];
    Hkdf::<Sha256>::new(Some(&salt), &rnd(1))
        .expand(b"nonce", &mut nonce)
        .unwrap();
    assert_eq!(sealed.nonce, nonce);
}

#[test]
fn the_id_of_two_accounts_conversation_is_under_the_dm_label() {
    let bytes = [1001u64.to_le_bytes(), 1002u64.to_le_bytes()].concat();
    assert_eq!(
        conv::dm(1002, 1001),
        first16(under("psibase chat/1/dm", &bytes))
    );
}

#[test]
fn a_groups_id_is_under_the_group_label() {
    let bytes = [&1001u64.to_le_bytes()[..], &[0x5A; 16][..]].concat();
    assert_eq!(
        conv::group(1001, &[0x5A; 16]),
        first16(under("psibase chat/1/group", &bytes))
    );
}

#[test]
fn a_state_entrys_id_is_under_the_state_label() {
    let entry = Entry {
        key: "draft".to_string(),
        value: vec![1, 2, 3],
        lamport: 4,
        device: [5; 16],
        deleted: false,
    };
    assert_eq!(
        entry_digest(&entry),
        first16(under("psibase chat/1/state", &pack(&entry).unwrap()))
    );
}

#[test]
fn a_states_snapshot_is_under_the_state_label() {
    let mut state = StateMap::new([5; 16]);
    state.set("draft", b"one").unwrap();
    state.set("read/a", b"10").unwrap();
    assert_eq!(
        state.snapshot(),
        under("psibase chat/1/state", &state.digests().concat())
    );
}

#[test]
fn a_knock_is_signed_under_the_knock_label() {
    let (alice, bob) = (who(1), who(2));
    let knock = make_knock(
        &alice.id,
        alice.account,
        alice.version,
        bob.account,
        1000,
        [7; 16],
    );
    assert!(signed(
        &alice,
        "psibase chat/1/knock",
        &pack(&knock.knock).unwrap(),
        &knock.sig
    ));
}

#[test]
fn a_welcome_is_signed_under_the_welcome_label() {
    let (alice, bob) = (who(1), who(2));
    let knock = make_knock(
        &alice.id,
        alice.account,
        alice.version,
        bob.account,
        1000,
        [7; 16],
    );
    let welcome = make_welcome(&bob.id, bob.account, bob.version, &knock, 2000);
    assert!(signed(
        &bob,
        "psibase chat/1/welcome",
        &pack(&welcome.welcome).unwrap(),
        &welcome.sig
    ));
}

#[test]
fn a_rooms_line_is_signed_under_the_room_line_label() {
    let alice = who(1);
    let line = make_room_line(
        &alice.id,
        named("lobby"),
        [9; 16],
        alice.account,
        alice.version,
        1000,
        0,
        "hello",
        None,
        &[],
    )
    .unwrap();
    assert!(signed(
        &alice,
        "psibase chat/1/room-line",
        &pack(&line.line).unwrap(),
        &line.sig
    ));
}

#[test]
fn a_rooms_note_is_signed_under_the_room_note_label() {
    let alice = who(1);
    let note = make_room_note(
        &alice.id,
        named("lobby"),
        alice.account,
        alice.version,
        1000,
        RoomNoteWhat::Pin(None),
    )
    .unwrap();
    assert!(signed(
        &alice,
        "psibase chat/1/room-note",
        &pack(&note.note).unwrap(),
        &note.sig
    ));
}

/// The author as 8 bytes little endian, then the 32 bytes it signed.
fn author_and(author: Account, signed: &[u8; 32]) -> Vec<u8> {
    [&author.to_le_bytes()[..], &signed[..]].concat()
}

#[test]
fn a_rooms_lines_id_is_under_the_line_id_label() {
    let alice = who(1);
    let line = make_room_line(
        &alice.id,
        named("lobby"),
        [9; 16],
        alice.account,
        alice.version,
        1000,
        0,
        "hello",
        Some([3; 16]),
        &[[4; 16]],
    )
    .unwrap()
    .line;
    // What its author signed: under the line's label, the packed record.
    let signed = under("psibase chat/1/room-line", &pack(&line).unwrap());
    assert_eq!(room_line_signed(&line), Ok(signed));
    // The id: under the label of a line's id, the author and those 32 bytes; of that, the first 16 bytes.
    let id = first16(under(
        "psibase chat/1/id-of-room-line",
        &author_and(alice.account, &signed),
    ));
    assert_eq!(room_line_id(&line), Ok(id));
    // And by the 32 bytes alone, with nothing of the line at hand.
    assert_eq!(room_line_id_of(alice.account, &signed), id);
}

#[test]
fn a_rooms_notes_id_is_under_the_note_id_label() {
    let alice = who(1);
    let note = make_room_note(
        &alice.id,
        named("lobby"),
        alice.account,
        alice.version,
        1000,
        RoomNoteWhat::Pin(Some([3; 16])),
    )
    .unwrap()
    .note;
    let signed = under("psibase chat/1/room-note", &pack(&note).unwrap());
    let id = first16(under(
        "psibase chat/1/id-of-room-note",
        &author_and(alice.account, &signed),
    ));
    assert_eq!(room_note_id(&note), Ok(id));
    // The same author and the same 32 bytes, taken as a line's: another id.
    assert_ne!(room_line_id_of(alice.account, &signed), id);
}

// ------------------------------------------------------ what has no label

#[test]
fn a_content_is_named_by_its_plain_sha256() {
    let bytes = b"the bytes of a picture";
    let plain: [u8; 32] = Sha256::digest(bytes).into();
    assert_eq!(PictureRef::of(bytes, "image/png").hash, plain);
    assert_eq!(part_id(bytes), first16(plain));
}

#[test]
fn an_operations_place_in_its_log_is_its_plain_sha256() {
    let alice = who(1);
    let op = sign_op(&alice.id, Op::default(), alice.account, alice.version);
    let plain: [u8; 32] = Sha256::digest(pack(&op).unwrap()).into();
    assert_eq!(op_hash(&op), plain);
}

/// What binds a sealed message's header and a kept row's place is a hash
/// with no label, inside what is sealed: nothing but the bytes shows it.
/// These are the bytes the code made before the labels had a table; a
/// device holds rows, and mail is on its way, made so.
#[test]
fn what_is_sealed_and_what_is_kept_keep_their_bytes() {
    let (alice, bob) = (who(1), who(2));
    let (_, sealed) = sealed_by(&alice, &bob);
    assert_eq!(
        hex(&Sha256::digest(pack(&sealed).unwrap())),
        "2b89e316cd0e7dbafb15b7c5b94fc3987a5f24f9b97e3dd21871dd4124f87b0b"
    );
    let row = seal_row(
        alice.id.store_key(),
        "messages",
        b"conv1/0",
        b"the chunk",
        &[7; 12],
    )
    .unwrap();
    assert_eq!(
        hex(&Sha256::digest(&row)),
        "53e68c2297cd5e79c1c365b5419c0d8c39104782d15073b92034c45863cb7d22"
    );
}
