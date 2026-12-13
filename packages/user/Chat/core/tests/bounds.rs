mod common;
use chat_core::conv;
use chat_core::keys::{self, valid_key};
use chat_core::wire::{self, *};
use common::*;
use psio::pssz::Pssz;
use psio::{PsszPack, PsszUnpack};

// Twins of the bounded records: the same layout, every bound one higher.
// A twin packs a field one over the real bound; the real record must
// refuse those bytes, and take the twin's bytes at exactly the bound.

#[derive(PsszPack, PsszUnpack, Clone)]
struct SealedT {
    suite: u8,
    from: u64,
    from_version: u32,
    #[psio(max = 41)]
    slots: Vec<Slot>,
    nonce: [u8; 12],
    #[psio(max = 262145)]
    text: Vec<u8>,
    sig: [u8; 64],
}
#[derive(PsszPack, PsszUnpack, Clone)]
struct MessageT {
    id: [u8; 16],
    conv: [u8; 16],
    sent_ms: u64,
    body: BodyT,
}
#[derive(PsszPack, PsszUnpack, Clone)]
enum BodyT {
    Text(TextT),
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct TextT {
    #[psio(max = 8001)]
    text: String,
    reply_to: Option<[u8; 16]>,
    #[psio(max = 9)]
    attachments: Vec<AttachmentT>,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct AttachmentT {
    #[psio(max = 256)]
    name: String,
    #[psio(max = 128)]
    mime: String,
    #[psio(max = 256001)]
    bytes: Vec<u8>,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct ReactT {
    target: [u8; 16],
    #[psio(max = 33)]
    emoji: String,
    on: bool,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct ReceiptT {
    #[psio(max = 257)]
    delivered: Vec<[u8; 16]>,
    #[psio(max = 257)]
    read: Vec<[u8; 16]>,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct GroupOpsT {
    #[psio(max = 129)]
    ops: Vec<SignedOp>,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct GroupPictureT {
    op: SignedOp,
    #[psio(max = 8193)]
    bytes: Vec<u8>,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct PictureRefT {
    hash: [u8; 32],
    #[psio(max = 128)]
    mime: String,
    size: u32,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct SdpT {
    #[psio(max = 12001)]
    sdp: String,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct OwnT {
    #[psio(max = 257)]
    entries: Vec<EntryT>,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct EntryT {
    #[psio(max = 129)]
    key: String,
    #[psio(max = 8193)]
    value: Vec<u8>,
    lamport: u64,
    device: [u8; 16],
    deleted: bool,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct CreateT {
    #[psio(max = 65)]
    name: String,
    #[psio(max = 32)]
    members: Vec<u64>,
    salt: [u8; 16],
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct MembersT {
    #[psio(max = 33)]
    members: Vec<u64>,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct NameT {
    #[psio(max = 65)]
    name: String,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct PartT {
    id: [u8; 16],
    index: u16,
    count: u16,
    #[psio(max = 16001)]
    bytes: Vec<u8>,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct AckT {
    #[psio(max = 257)]
    ids: Vec<[u8; 16]>,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct CallOfferT {
    video: bool,
    join: bool,
    fp: [u8; 32],
    #[psio(max = 12001)]
    sdp: String,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct CallAnswerT {
    video: bool,
    fp: [u8; 32],
    offer_fp: [u8; 32],
    #[psio(max = 12001)]
    sdp: String,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct CallRosterT {
    #[psio(max = 9)]
    parties: Vec<chat_core::wire::CallParty>,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct HaveT {
    space: Space,
    more: bool,
    #[psio(max = 1001)]
    ids: Vec<[u8; 16]>,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct WantT {
    space: Space,
    #[psio(max = 1001)]
    ids: Vec<[u8; 16]>,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct StateEntriesT {
    #[psio(max = 65)]
    entries: Vec<EntryT>,
}
#[derive(PsszPack, PsszUnpack, Clone)]
struct RowT {
    nonce: [u8; 12],
    #[psio(max = 1048577)]
    sealed: Vec<u8>,
}
#[derive(PsszPack, PsszUnpack, Clone, Default)]
struct RowAadT {
    #[psio(max = 65)]
    table: String,
    #[psio(max = 1025)]
    key: Vec<u8>,
}

/// The real record takes the twin's bytes with the field at its bound and
/// refuses them with the field one over.
fn bounded<B, T>(field: &str, at: &T, over: &T)
where
    B: psio::pssz::PsszPack<Pssz> + psio::pssz::PsszUnpack<Pssz>,
    T: psio::pssz::PsszPack<Pssz>,
{
    let at = psio::to_pssz(at);
    let over = psio::to_pssz(over);
    assert!(psio::from_pssz::<B>(&at).is_ok(), "{field}: at the bound");
    assert!(
        psio::from_pssz::<B>(&over).is_err(),
        "{field}: one over the bound was read"
    );
}

fn s(n: usize) -> String {
    "x".repeat(n)
}
fn ids(n: usize) -> Vec<[u8; 16]> {
    vec![[3; 16]; n]
}

#[test]
fn every_unpack_refuses_a_field_over_its_bound() {
    let slot = Slot {
        to: 1,
        version: 1,
        wrapped: [0; 81],
    };
    let sealed = |slots: usize, text: usize| SealedT {
        suite: 2,
        from: 1,
        from_version: 1,
        slots: vec![slot.clone(); slots],
        nonce: [0; 12],
        text: vec![0; text],
        sig: [0; 64],
    };
    bounded::<Sealed, _>(
        "Sealed.slots",
        &sealed(MAX_SLOTS, 16),
        &sealed(MAX_SLOTS + 1, 16),
    );
    bounded::<Sealed, _>(
        "Sealed.text",
        &sealed(1, MAX_SEALED),
        &sealed(1, MAX_SEALED + 1),
    );

    let text = |t: usize, a: usize| TextT {
        text: s(t),
        reply_to: None,
        attachments: vec![AttachmentT::default(); a],
    };
    bounded::<Text, _>("Text.text", &text(MAX_TEXT, 0), &text(MAX_TEXT + 1, 0));
    bounded::<Text, _>(
        "Text.attachments",
        &text(1, MAX_ATTACHMENTS),
        &text(1, MAX_ATTACHMENTS + 1),
    );
    let att = |n: usize, m: usize, b: usize| AttachmentT {
        name: s(n),
        mime: s(m),
        bytes: vec![0; b],
    };
    bounded::<Attachment, _>(
        "Attachment.name",
        &att(MAX_ATTACHMENT_NAME, 1, 1),
        &att(MAX_ATTACHMENT_NAME + 1, 1, 1),
    );
    bounded::<Attachment, _>(
        "Attachment.mime",
        &att(1, MAX_MIME, 1),
        &att(1, MAX_MIME + 1, 1),
    );
    bounded::<Attachment, _>("Attachment.bytes", &att(1, 1, 256_000), &att(1, 1, 256_001));
    let react = |n: usize| ReactT {
        target: [0; 16],
        emoji: s(n),
        on: true,
    };
    bounded::<React, _>("React.emoji", &react(MAX_EMOJI), &react(MAX_EMOJI + 1));
    let receipt = |d: usize, r: usize| ReceiptT {
        delivered: ids(d),
        read: ids(r),
    };
    bounded::<Receipt, _>(
        "Receipt.delivered",
        &receipt(MAX_RECEIPT_IDS, 0),
        &receipt(MAX_RECEIPT_IDS + 1, 0),
    );
    bounded::<Receipt, _>(
        "Receipt.read",
        &receipt(0, MAX_RECEIPT_IDS),
        &receipt(0, MAX_RECEIPT_IDS + 1),
    );
    let ops = |n: usize| GroupOpsT {
        ops: vec![SignedOp::default(); n],
    };
    bounded::<GroupOps, _>("GroupOps.ops", &ops(MAX_OPS), &ops(MAX_OPS + 1));
    let picture = |n: usize| GroupPictureT {
        op: SignedOp::default(),
        bytes: vec![0; n],
    };
    bounded::<chat_core::wire::GroupPicture, _>(
        "GroupPicture.bytes",
        &picture(chat_core::wire::MAX_PICTURE_BYTES),
        &picture(chat_core::wire::MAX_PICTURE_BYTES + 1),
    );
    let named = |n: usize| PictureRefT {
        hash: [0; 32],
        mime: s(n),
        size: 1,
    };
    bounded::<chat_core::wire::PictureRef, _>(
        "PictureRef.mime",
        &named(MAX_MIME),
        &named(MAX_MIME + 1),
    );
    bounded::<Sdp, _>(
        "Sdp.sdp",
        &SdpT { sdp: s(MAX_SDP) },
        &SdpT {
            sdp: s(MAX_SDP + 1),
        },
    );
    let call = |n: usize| CallOfferT {
        video: true,
        join: false,
        fp: [0; 32],
        sdp: s(n),
    };
    bounded::<chat_core::wire::CallOffer, _>("CallOffer.sdp", &call(MAX_SDP), &call(MAX_SDP + 1));
    let answer = |n: usize| CallAnswerT {
        video: true,
        fp: [0; 32],
        offer_fp: [0; 32],
        sdp: s(n),
    };
    bounded::<chat_core::wire::CallAnswer, _>(
        "CallAnswer.sdp",
        &answer(MAX_SDP),
        &answer(MAX_SDP + 1),
    );
    let roster = |n: usize| CallRosterT {
        parties: vec![chat_core::wire::CallParty::default(); n],
    };
    bounded::<chat_core::wire::CallRoster, _>("CallRoster.parties", &roster(8), &roster(9));
    let entry = |k: usize, v: usize| EntryT {
        key: s(k),
        value: vec![0; v],
        lamport: 1,
        device: [0; 16],
        deleted: false,
    };
    bounded::<Entry, _>(
        "Entry.key",
        &entry(MAX_STATE_KEY, 1),
        &entry(MAX_STATE_KEY + 1, 1),
    );
    bounded::<Entry, _>(
        "Entry.value",
        &entry(1, MAX_STATE_VALUE),
        &entry(1, MAX_STATE_VALUE + 1),
    );
    let own = |n: usize| OwnT {
        entries: vec![entry(1, 1); n],
    };
    bounded::<Own, _>("Own.entries", &own(MAX_ENTRIES), &own(MAX_ENTRIES + 1));
    let state = |n: usize| StateEntriesT {
        entries: vec![entry(1, 1); n],
    };
    bounded::<StateEntries, _>(
        "StateEntries.entries",
        &state(MAX_FRAME_ENTRIES),
        &state(MAX_FRAME_ENTRIES + 1),
    );
    let create = |n: usize, m: usize| CreateT {
        name: s(n),
        members: vec![5; m],
        salt: [0; 16],
    };
    bounded::<Create, _>(
        "Create.name",
        &create(MAX_GROUP_NAME, 1),
        &create(MAX_GROUP_NAME + 1, 1),
    );
    bounded::<Create, _>(
        "Create.members",
        &create(1, MAX_MEMBERS - 1),
        &create(1, MAX_MEMBERS),
    );
    let members = |n: usize| MembersT {
        members: vec![5; n],
    };
    bounded::<Members, _>(
        "Members.members",
        &members(MAX_MEMBERS),
        &members(MAX_MEMBERS + 1),
    );
    bounded::<Name, _>(
        "Name.name",
        &NameT {
            name: s(MAX_GROUP_NAME),
        },
        &NameT {
            name: s(MAX_GROUP_NAME + 1),
        },
    );
    let part = |n: usize| PartT {
        id: [0; 16],
        index: 0,
        count: 1,
        bytes: vec![0; n],
    };
    bounded::<Part, _>(
        "Part.bytes",
        &part(MAX_PART_BYTES),
        &part(MAX_PART_BYTES + 1),
    );
    bounded::<Ack, _>(
        "Ack.ids",
        &AckT {
            ids: ids(MAX_RECEIPT_IDS),
        },
        &AckT {
            ids: ids(MAX_RECEIPT_IDS + 1),
        },
    );
    let have = |n: usize| HaveT {
        space: Space::default(),
        more: false,
        ids: ids(n),
    };
    bounded::<Have, _>(
        "Have.ids",
        &have(MAX_IDS_PER_FRAME),
        &have(MAX_IDS_PER_FRAME + 1),
    );
    let want = |n: usize| WantT {
        space: Space::default(),
        ids: ids(n),
    };
    bounded::<Want, _>(
        "Want.ids",
        &want(MAX_IDS_PER_FRAME),
        &want(MAX_IDS_PER_FRAME + 1),
    );
    let row = |n: usize| RowT {
        nonce: [0; 12],
        sealed: vec![0; n],
    };
    bounded::<Row, _>("Row.sealed", &row(MAX_ROW), &row(MAX_ROW + 1));
    let aad = |t: usize, k: usize| RowAadT {
        table: s(t),
        key: vec![0; k],
    };
    bounded::<RowAad, _>(
        "RowAad.table",
        &aad(MAX_ROW_TABLE, 1),
        &aad(MAX_ROW_TABLE + 1, 1),
    );
    bounded::<RowAad, _>("RowAad.key", &aad(1, MAX_ROW_KEY), &aad(1, MAX_ROW_KEY + 1));
}

#[test]
fn an_over_long_field_deep_inside_a_message_refuses_the_whole_message() {
    let message = |t: usize| MessageT {
        id: [1; 16],
        conv: [2; 16],
        sent_ms: 3,
        body: BodyT::Text(TextT {
            text: s(t),
            reply_to: None,
            attachments: vec![],
        }),
    };
    let ok = psio::to_pssz(&message(MAX_TEXT));
    let got = wire::unpack::<Message>(&ok).unwrap();
    assert!(matches!(got.body, Body::Text(ref t) if t.text.len() == MAX_TEXT));
    assert_eq!(
        wire::unpack::<Message>(&psio::to_pssz(&message(MAX_TEXT + 1))),
        Err(WireError::Malformed)
    );
}

#[test]
fn pack_refuses_a_field_over_its_bound_too() {
    let long = Message {
        id: [1; 16],
        conv: [2; 16],
        sent_ms: 3,
        body: Body::Text(Text {
            text: s(MAX_TEXT + 1),
            reply_to: None,
            attachments: vec![],
        }),
    };
    assert_eq!(wire::pack(&long), Err(WireError::Malformed));
    let alice = who(1);
    assert!(seal(&alice, &[alice.pin()], &long, &rnd(1)).is_err());
    let part = Part {
        id: [0; 16],
        index: 0,
        count: 1,
        bytes: vec![0; MAX_PART_BYTES + 1],
    };
    assert_eq!(
        chat_core::schema::pack(&Frame::Part(part)),
        Err(WireError::Malformed)
    );
    let ack = Ack {
        ids: ids(MAX_RECEIPT_IDS + 1),
    };
    assert_eq!(
        chat_core::schema::pack(&Frame::Ack(ack)),
        Err(WireError::Malformed)
    );
}

#[test]
fn unpack_refuses_too_many_bytes_before_reading_and_garbage_after() {
    assert_eq!(
        open_frame(&vec![0u8; MAX_FRAME + 1]),
        Err(WireError::TooLarge)
    );
    assert_eq!(
        wire::unpack::<Sealed>(&vec![0u8; MAX_SEALED + 1]),
        Err(WireError::TooLarge)
    );
    assert_eq!(
        wire::unpack::<SignedOp>(&vec![0u8; 2000]),
        Err(WireError::TooLarge)
    );
    assert_eq!(open_frame(&[]), Err(WireError::Malformed));
    assert_eq!(
        open_frame(&[200, 1, 2, 3]),
        Err(WireError::Malformed),
        "no such alternative"
    );
    assert_eq!(
        wire::unpack::<Sealed>(&[1, 2, 3]),
        Err(WireError::Malformed)
    );
    // A real frame, cut short at every length, and with every byte set to 0xFF:
    // an error or another value, never a panic and never something that opens.
    // (In pssz the last variable field of a record ends where the record
    // ends, so a cut inside `text` is a well-formed envelope with a
    // shorter text: the signature is what refuses it.)
    let alice = who(1);
    let sealed = seal(&alice, &[alice.pin()], &text([1; 16], 1, "hello"), &rnd(1)).unwrap();
    let frame = chat_core::schema::pack(&Frame::Mail(sealed.clone())).unwrap();
    let opens = |bytes: &[u8]| match open_frame(bytes) {
        Ok(Frame::Mail(s)) if s == sealed => true,
        Ok(Frame::Mail(s)) => {
            assert!(open(&alice, &s, &alice.pin()).is_err());
            false
        }
        _ => false,
    };
    assert!(opens(&frame));
    for n in 0..frame.len() {
        assert!(!opens(&frame[..n]), "cut at {n}");
        let mut bad = frame.clone();
        bad[n] = 0xFF;
        // (Bytes 12 to 15 are the envelope's schema version: a mail of a
        // LATER version is read by this build, as the schema's rule says.)
        if bad != frame && !(12..16).contains(&n) {
            assert!(!opens(&bad), "byte {n}");
        }
    }
    // A frame holding a whole frame's worth of mail is over the frame limit.
    let big = Sealed {
        suite: 2,
        from: 1,
        from_version: 1,
        slots: vec![],
        nonce: [0; 12],
        text: vec![0; MAX_FRAME],
        sig: [0; 64],
    };
    assert!(!wire::fits_frame(wire::pack(&big).unwrap().len()));
    assert_eq!(
        open_frame(&chat_core::schema::pack(&Frame::Mail(big)).unwrap()),
        Err(WireError::TooLarge)
    );
}

#[test]
fn every_frame_and_body_round_trips() {
    let id = [7u8; 16];
    let op = SignedOp::default();
    let entry = Entry {
        key: "k".into(),
        value: vec![1, 2],
        lamport: 9,
        device: id,
        deleted: false,
    };
    let call = |what: CallWhat| {
        Body::Call(chat_core::wire::CallSignal {
            call: id,
            from_device: id,
            to_device: Some(id),
            what,
        })
    };
    let bodies = vec![
        Body::Text(Text {
            text: "héllo".into(),
            reply_to: Some(id),
            attachments: vec![Attachment {
                name: "a".into(),
                mime: "b/c".into(),
                bytes: vec![1, 2, 3],
            }],
        }),
        Body::React(React {
            target: id,
            emoji: "🎉".into(),
            on: false,
        }),
        Body::Receipt(Receipt {
            delivered: vec![id],
            read: vec![id, id],
        }),
        Body::Group(GroupOps {
            ops: vec![op.clone()],
        }),
        Body::Missed(Missed {
            call: id,
            video: true,
        }),
        Body::Intro(Intro {
            from_device: id,
            to_device: None,
            cid: [1; 8],
            what: IntroWhat::Hello,
        }),
        Body::Intro(Intro {
            from_device: id,
            to_device: Some(id),
            cid: [1; 8],
            what: IntroWhat::Offer(Sdp { sdp: "v=0".into() }),
        }),
        Body::Intro(Intro {
            from_device: id,
            to_device: Some(id),
            cid: [1; 8],
            what: IntroWhat::Answer(Sdp { sdp: "v=0".into() }),
        }),
        Body::Intro(Intro {
            from_device: id,
            to_device: Some(id),
            cid: [1; 8],
            what: IntroWhat::Bye,
        }),
        Body::Own(Own {
            entries: vec![entry.clone()],
        }),
        Body::Picture(chat_core::wire::GroupPicture {
            op: op.clone(),
            bytes: vec![9, 8, 7],
        }),
        call(CallWhat::Offer(chat_core::wire::CallOffer {
            video: true,
            join: false,
            fp: [1; 32],
            sdp: "v=0".into(),
        })),
        call(CallWhat::Answer(chat_core::wire::CallAnswer {
            video: false,
            fp: [2; 32],
            offer_fp: [1; 32],
            sdp: "v=0".into(),
        })),
        call(CallWhat::Ringing),
        call(CallWhat::Decline),
        call(CallWhat::Busy),
        call(CallWhat::Hangup(chat_core::wire::CallEnd {
            reason: chat_core::wire::call_end::TIMEOUT,
        })),
        call(CallWhat::Taken(chat_core::wire::CallTaken {
            device: id,
            accepted: true,
        })),
        call(CallWhat::Media(chat_core::wire::CallMedia {
            audio: true,
            video: false,
        })),
        call(CallWhat::Roster(chat_core::wire::CallRoster {
            parties: vec![chat_core::wire::CallParty {
                account: 7,
                device: id,
            }],
        })),
    ];
    for body in bodies {
        let m = Message {
            id,
            conv: id,
            sent_ms: 1,
            body,
        };
        assert_eq!(
            wire::unpack::<Message>(&wire::pack(&m).unwrap()),
            Ok(m.clone())
        );
        // The JSON form a plugin hands to a view round-trips too.
        let json = psio::to_json(&m);
        assert_eq!(psio::from_json::<Message>(&json).unwrap(), m, "{json}");
    }
    let alice = who(1);
    let sealed = seal(&alice, &[alice.pin()], &text(id, 1, "x"), &rnd(1)).unwrap();
    let space = Space {
        kind: SPACE_STATE,
        conv: [0; 16],
    };
    let frames = vec![
        Frame::Hello(make_hello(&alice, id, [1; 32], [2; 32], [3; 32])),
        Frame::Proof(Proof { sig: [4; 64] }),
        Frame::Mail(sealed.clone()),
        Frame::Part(Part {
            id,
            index: 1,
            count: 2,
            bytes: vec![1, 2, 3],
        }),
        Frame::Typing(Typing { conv: id, on: true }),
        Frame::Ack(Ack { ids: vec![id] }),
        Frame::Summary(Summary {
            space,
            count: 3,
            xor: id,
        }),
        Frame::Have(Have {
            space,
            more: true,
            ids: vec![id],
        }),
        Frame::Want(Want {
            space,
            ids: vec![id],
        }),
        Frame::State(StateEntries {
            entries: vec![entry],
        }),
        Frame::CallOffer(sealed.clone()),
        Frame::CallAnswer(sealed.clone()),
        Frame::Call(sealed.clone()),
        Frame::Fetched(chat_core::wire::Fetched {
            space,
            sent: 2,
            missing: 1,
        }),
    ];
    for f in frames {
        let bytes = chat_core::schema::pack(&f).unwrap();
        assert_eq!(open_frame(&bytes), Ok(f));
    }
}

// --------------------------------------------------------------------- keys

#[test]
fn two_devices_with_one_passkey_have_the_same_keys_and_another_passkey_or_network_has_others() {
    let a = who(0x11);
    let b = a.other_device();
    assert_eq!(a.pin(), b.pin());
    assert_eq!(a.store_key().bytes(), b.store_key().bytes());
    assert_eq!(a.own_key(), b.own_key());
    let other_passkey = a.replaced(0x12).at_version(1);
    let other_chain = a.on_chain([0xD5; 32]);
    for other in [&other_passkey, &other_chain] {
        assert_ne!(a.pin().enc, other.pin().enc);
        assert_ne!(a.pin().sign, other.pin().sign);
        assert_ne!(a.store_key().bytes(), other.store_key().bytes());
        assert_ne!(a.own_key(), other.own_key());
    }
    // Another account with the same vault secret has other keys too.
    let other_account = a.claiming(77, 1);
    assert_ne!(a.pin().enc, other_account.pin().enc);
    assert_ne!(a.store_key().bytes(), other_account.store_key().bytes());
    // The four keys of one account are four keys.
    assert_ne!(a.pin().enc, a.pin().sign);
    assert_ne!(*a.store_key().bytes(), a.own_key());
    assert!(valid_key(&a.pin().enc) && valid_key(&a.pin().sign));
    assert!(!valid_key(&[0; 33]) && !valid_key(&[0xFF; 33]));
}

/// THE STORE KEY AND THE OWN-DEVICE KEY are the vault's own secrets for
/// two contexts: two keys, and neither is what opening a box answers for
/// the same context, whoever's one-time key the box has.
#[test]
fn the_store_key_and_the_own_key_are_the_vaults_secrets_for_their_contexts_and_no_box_gives_them() {
    assert_eq!(
        (keys::STORE_CONTEXT, keys::OWN_CONTEXT),
        (&b"chat/store/1"[..], &b"chat/own/1"[..])
    );
    let alice = who(1);
    assert_eq!(
        *alice.store_key().bytes(),
        alice.app_secret(keys::STORE_CONTEXT)
    );
    assert_ne!(*alice.store_key().bytes(), alice.own_key());
    // A box sealed to her under the store's context, by anybody, and a box "to herself" whose one-time key is
    // her own public key: the secret the vault answers for either is not the store key.
    let boxed = psibase_app_keys::seal_to(
        &alice.pin().enc,
        &alice.pin().scope(),
        keys::STORE_CONTEXT,
        &[0; 32],
        &[7; 32],
    )
    .unwrap();
    let (eph, _) = psibase_app_keys::split_sealed(&boxed).unwrap();
    for eph in [eph, alice.pin().enc] {
        assert_ne!(
            alice.decap(&eph, keys::STORE_CONTEXT),
            *alice.store_key().bytes()
        );
        assert_ne!(alice.decap(&eph, keys::OWN_CONTEXT), alice.own_key());
    }
}

#[test]
fn key_derivation_vectors_are_stable() {
    let id = who(1);
    let got = [
        hex(&id.pin().enc),
        hex(&id.pin().sign),
        hex(id.store_key().bytes()),
        hex(&id.own_key()),
        hex(&conv::dm(1001, 1002)),
        hex(&conv::group(1001, &[0x5A; 16])),
    ];
    let want = [
        // account 1001's keys in Chat on the test network: sealed to, signs
        "03de2dc4f18e66125fe5db2c8449738686682848fa6fb1e17a316490ba86effc94",
        "0264af506b4f77c52f2aea1273128a19c4be8a4a404e1a81582b00a710907ec15b",
        // its store key and its own-devices key: the vault's own secrets for `chat/store/1` and `chat/own/1`
        // (checked apart from this code: HMAC and HKDF of Python's standard library over the same inputs)
        "4d504584edf558eb509ddb0c6b25790b769d26e47ba472de7d8e89194dc7fc07",
        "cdd24d21c835d354953b9a901af9cdeb9cf908f0434fb7929e44ec822364ca83",
        // conv::dm(1001, 1002), conv::group(1001, 5a..5a)
        "4abd9f67489afa14f867cf80d7ce8609",
        "6efda1fcfae12a200d3f8fc82c8f0dc1",
    ];
    assert_eq!(got, want);
}

// -------------------------------------------------------------------- sizes

#[test]
fn sizes_of_what_travels_fit_their_carriers() {
    let people: Vec<Who> = (1..=32).map(who).collect();
    let pins: Vec<_> = people.iter().map(|p| p.pin()).collect();
    let (alice, bob) = (&people[0], &people[1]);
    let hundred = "x".repeat(100);

    let dm = text(conv::dm(alice.account, bob.account), 1, &hundred);
    let one = wire::pack(&seal(&alice, &[bob.pin(), alice.pin()], &dm, &rnd(1)).unwrap()).unwrap();
    let group = text([9; 16], 1, &hundred);
    let all = wire::pack(&seal(&alice, &pins, &group, &rnd(1)).unwrap()).unwrap();
    let hello = chat_core::schema::pack(&Frame::Hello(make_hello(
        &alice, [1; 16], [2; 32], [3; 32], [4; 32],
    )))
    .unwrap();
    let intro = Message {
        id: [1; 16],
        conv: conv::dm(alice.account, bob.account),
        sent_ms: 1,
        body: Body::Intro(Intro {
            from_device: [1; 16],
            to_device: Some([2; 16]),
            cid: [3; 8],
            what: IntroWhat::Offer(Sdp {
                sdp: "a".repeat(700),
            }),
        }),
    };
    let intro_sealed = wire::pack(&seal(&alice, &[bob.pin()], &intro, &rnd(1)).unwrap()).unwrap();
    let intro_frame = chat_core::schema::pack(&Frame::Intro(
        wire::unpack::<Sealed>(&intro_sealed).unwrap(),
    ))
    .unwrap();
    let presence = Message {
        body: Body::Intro(Intro {
            from_device: [1; 16],
            to_device: None,
            cid: [3; 8],
            what: IntroWhat::Hello,
        }),
        ..intro.clone()
    };
    let presence = wire::pack(&seal(&alice, &[alice.pin()], &presence, &rnd(1)).unwrap()).unwrap();
    let max_text = text([9; 16], 1, &"x".repeat(MAX_TEXT));
    let full = wire::pack(&seal(&alice, &pins, &max_text, &rnd(1)).unwrap()).unwrap();

    println!(
        "SIZE sealed 100-char text, 1 recipient + own slot: {}",
        one.len()
    );
    println!("SIZE sealed 100-char text, 32 slots: {}", all.len());
    println!("SIZE Hello frame: {}", hello.len());
    println!(
        "SIZE sealed Intro offer with 700-byte SDP, 1 slot: {} (as Frame::Mail {})",
        intro_sealed.len(),
        intro_frame.len()
    );
    println!("SIZE sealed Intro presence to self: {}", presence.len());
    println!("SIZE sealed {MAX_TEXT}-byte text, 32 slots: {}", full.len());

    assert!(one.len() <= 600);
    let enveloped = |sealed: &[u8]| {
        chat_core::schema::pack(&Frame::Mail(wire::unpack::<Sealed>(sealed).unwrap()))
            .unwrap()
            .len()
    };
    assert_eq!(
        enveloped(&one),
        one.len() + chat_core::schema::mail_overhead()
    );
    println!(
        "SIZE the envelope around a mail: {} bytes",
        chat_core::schema::mail_overhead()
    );
    // (A slot is 93 bytes: the account, the version, a one-time key and the boxed content key.)
    assert!(all.len() <= 3400 && enveloped(&all) <= MAX_MAILBOX);
    assert!(hello.len() <= 256);
    assert!(
        intro_frame.len() <= MAX_SIGNAL,
        "an offer with a 700-byte SDP fits one signalling event"
    );
    assert!(
        enveloped(&full) <= MAX_MAILBOX,
        "the longest text to a full group fits the mailbox, in its envelope"
    );
    assert!(wire::fits_frame(enveloped(&full)));
}
