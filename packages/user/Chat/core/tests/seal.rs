mod common;
use chat_core::conv;
use chat_core::keys;
use chat_core::keys::PinnedKey;
use chat_core::seal::{to_sign, unpack, verify, Kind, OpenError, SealError};
use chat_core::wire::{self, Attachment, Body, Message, Sealed, Text, MAX_MAILBOX, MAX_SLOTS};
use common::*;

#[test]
fn a_message_to_one_account_round_trips_through_bytes() {
    let (alice, bob) = (who(1), who(2));
    let msg = text(conv::dm(alice.account, bob.account), 7, "hello bob");
    let sealed = seal(&alice, &[bob.pin(), alice.pin()], &msg, &rnd(1)).unwrap();
    let bytes = wire::pack(&sealed).unwrap();
    let back = unpack(&bytes, MAX_MAILBOX).unwrap();
    assert_eq!(back, sealed);
    assert_eq!(open(&bob, &back, &alice.pin()), Ok(msg));
}

#[test]
fn the_senders_own_slot_opens_on_its_other_device() {
    let (alice, bob) = (who(1), who(2));
    let msg = text(
        conv::dm(alice.account, bob.account),
        7,
        "for my other devices too",
    );
    let sealed = seal(&alice, &[bob.pin(), alice.pin()], &msg, &rnd(1)).unwrap();
    // Another device of alice: the same passkey, so the same vault and the same keys.
    let device2 = alice.other_device();
    assert_eq!(open(&device2, &sealed, &alice.pin()), Ok(msg));
}

#[test]
fn a_message_to_32_recipients_opens_for_each_and_for_nobody_else() {
    let people: Vec<Who> = (1..=32).map(who).collect();
    let pins: Vec<_> = people.iter().map(|p| p.pin()).collect();
    let msg = text([9; 16], 3, "to the whole group");
    let sealed = seal(&people[0], &pins, &msg, &rnd(2)).unwrap();
    assert_eq!(sealed.slots.len(), 32);
    for p in &people {
        assert_eq!(open(p, &sealed, &pins[0]), Ok(msg.clone()));
    }
    let outsider = who(99);
    assert_eq!(open(&outsider, &sealed, &pins[0]), Err(OpenError::NotForMe));
}

#[test]
fn an_attachment_round_trips_and_the_envelope_is_over_the_mailbox_limit() {
    let (alice, bob) = (who(1), who(2));
    let mut msg = text(conv::dm(alice.account, bob.account), 7, "a picture");
    if let Body::Text(t) = &mut msg.body {
        t.attachments.push(Attachment {
            name: "a.png".into(),
            mime: "image/png".into(),
            bytes: vec![0xAB; 100_000],
        });
        t.reply_to = Some([4; 16]);
    }
    let sealed = seal(&alice, &[bob.pin()], &msg, &rnd(1)).unwrap();
    let bytes = wire::pack(&sealed).unwrap();
    assert_eq!(unpack(&bytes, MAX_MAILBOX), Err(OpenError::TooLarge));
    let back = unpack(&bytes, wire::MAX_SEALED).unwrap();
    assert_eq!(open(&bob, &back, &alice.pin()), Ok(msg));
}

#[test]
fn seal_refuses_no_recipient_too_many_a_repeated_one_a_bad_key_and_an_oversize_message() {
    let alice = who(1);
    let msg = text([9; 16], 3, "x");
    assert_eq!(
        seal(&alice, &[], &msg, &rnd(1)),
        Err(SealError::NoRecipients)
    );
    let many: Vec<_> = (0..=MAX_SLOTS as u8).map(|n| who(n + 1).pin()).collect();
    assert_eq!(
        seal(&alice, &many, &msg, &rnd(1)),
        Err(SealError::TooManyRecipients)
    );
    assert_eq!(
        seal(&alice, &[alice.pin(), alice.pin()], &msg, &rnd(1)),
        Err(SealError::DuplicateRecipient(alice.account))
    );
    let mut bad = who(2).pin();
    bad.enc = [7; 33];
    assert_eq!(
        seal(&alice, &[bad], &msg, &rnd(1)),
        Err(SealError::BadKey(bad.account))
    );
    let mut big = text([9; 16], 3, "x");
    if let Body::Text(Text { attachments, .. }) = &mut big.body {
        for _ in 0..2 {
            attachments.push(Attachment {
                name: "a".into(),
                mime: "b".into(),
                bytes: vec![1; 200_000],
            });
        }
    }
    assert_eq!(
        seal(&alice, &[alice.pin()], &big, &rnd(1)),
        Err(SealError::TooLarge)
    );
}

#[test]
fn fresh_random_gives_a_fresh_ephemeral_key_nonce_and_ciphertext_and_sealing_is_deterministic_in_its_inputs(
) {
    let (alice, bob) = (who(1), who(2));
    let msg = text(conv::dm(alice.account, bob.account), 7, "same text");
    let a = seal(&alice, &[bob.pin()], &msg, &rnd(1)).unwrap();
    let b = seal(&alice, &[bob.pin()], &msg, &rnd(2)).unwrap();
    let a2 = seal(&alice, &[bob.pin()], &msg, &rnd(1)).unwrap();
    assert_eq!(a, a2);
    assert_ne!(
        a.slots[0].wrapped[..33],
        b.slots[0].wrapped[..33],
        "the slot's one-time key"
    );
    assert_ne!(a.nonce, b.nonce);
    assert_ne!(a.text, b.text);
    assert_ne!(a.slots[0].wrapped, b.slots[0].wrapped);
    // The same random with another message does not repeat the keys.
    let other = text(conv::dm(alice.account, bob.account), 8, "other text");
    let c = seal(&alice, &[bob.pin()], &other, &rnd(1)).unwrap();
    assert_ne!(a.slots[0].wrapped[..33], c.slots[0].wrapped[..33]);
    assert_ne!(a.nonce, c.nonce);
    // EVERY SLOT HAS A ONE-TIME KEY OF ITS OWN.
    let two = seal(&alice, &[bob.pin(), alice.pin()], &msg, &rnd(1)).unwrap();
    assert_ne!(two.slots[0].wrapped[..33], two.slots[1].wrapped[..33]);
}

fn sample() -> (Who, Who, Sealed) {
    let (alice, bob) = (who(1), who(2));
    let msg = text(conv::dm(alice.account, bob.account), 7, "hello bob");
    let sealed = seal(&alice, &[bob.pin(), alice.pin()], &msg, &rnd(1)).unwrap();
    (alice, bob, sealed)
}

#[test]
fn tamper_any_flipped_byte_of_any_field_is_a_bad_signature() {
    let (alice, bob, sealed) = sample();
    let try_open = |s: &Sealed| open(&bob, s, &alice.pin());
    assert!(try_open(&sealed).is_ok());

    let mut s = sealed.clone();
    s.text[0] ^= 1;
    assert_eq!(try_open(&s), Err(OpenError::BadSignature), "text");
    let mut s = sealed.clone();
    let last = s.text.len() - 1;
    s.text[last] ^= 0x80;
    assert_eq!(try_open(&s), Err(OpenError::BadSignature), "tag");
    let mut s = sealed.clone();
    s.nonce[3] ^= 1;
    assert_eq!(try_open(&s), Err(OpenError::BadSignature), "nonce");
    let mut s = sealed.clone();
    s.slots[0].wrapped[5] ^= 1;
    assert_eq!(
        try_open(&s),
        Err(OpenError::BadSignature),
        "the slot's one-time key"
    );
    let mut s = sealed.clone();
    s.slots[0].wrapped[80] ^= 1;
    assert_eq!(try_open(&s), Err(OpenError::BadSignature), "slot");
    let mut s = sealed.clone();
    s.slots[1].version = 2;
    assert_eq!(try_open(&s), Err(OpenError::BadSignature), "slot version");
    let mut s = sealed.clone();
    s.slots.pop();
    assert_eq!(try_open(&s), Err(OpenError::BadSignature), "slot removed");
    let mut s = sealed.clone();
    s.sig[10] ^= 1;
    assert_eq!(try_open(&s), Err(OpenError::BadSignature), "sig");
    let mut s = sealed.clone();
    s.suite = 3;
    assert_eq!(try_open(&s), Err(OpenError::Malformed), "suite");
    // THE SUITE BEFORE THIS ONE (Chat's stand-in keys, on another curve) is not read at all.
    let mut s = sealed.clone();
    s.suite = 1;
    assert_eq!(try_open(&s), Err(OpenError::Malformed), "the old suite");

    // Every single byte of the packed envelope: nothing opens but the original.
    let bytes = wire::pack(&sealed).unwrap();
    for i in 0..bytes.len() {
        let mut b = bytes.clone();
        b[i] ^= 0x01;
        if let Ok(s) = unpack(&b, MAX_MAILBOX) {
            if s == sealed {
                continue;
            }
            assert!(try_open(&s).is_err(), "byte {i} flipped and it opened");
        }
    }
}

#[test]
fn tamper_from_names_another_account_or_version() {
    let (alice, bob, sealed) = sample();
    let carol = who(3);
    // `from` changed to carol: checked under carol's pin, not hers.
    let mut s = sealed.clone();
    s.from = carol.account;
    assert_eq!(open(&bob, &s, &carol.pin()), Err(OpenError::BadSignature));
    // ... and a caller that passes the wrong pin gets nothing either.
    assert_eq!(open(&bob, &s, &alice.pin()), Err(OpenError::BadSignature));
    // `from_version` changed: not the pinned version, whatever the signature.
    let mut s = sealed.clone();
    s.from_version = 2;
    assert_eq!(
        open(&bob, &s, &alice.pin()),
        Err(OpenError::WrongKeyVersion)
    );
    // The receiver pinned version 2 with the same keys: then the signature decides.
    let mut pin2 = alice.pin();
    pin2.version = 2;
    assert_eq!(open(&bob, &s, &pin2), Err(OpenError::BadSignature));
}

#[test]
fn tamper_by_the_sender_itself_is_caught_by_the_aead_not_only_the_signature() {
    // The sender signs whatever it likes: each binding below holds without
    // the signature's help.
    let (alice, bob, sealed) = sample();
    let try_open = |s: &Sealed| open(&bob, s, &alice.pin());

    let mut s = sealed.clone();
    s.text[0] ^= 1;
    resign(&mut s, &alice);
    assert_eq!(try_open(&s), Err(OpenError::Tampered), "text");
    let mut s = sealed.clone();
    s.nonce[0] ^= 1;
    resign(&mut s, &alice);
    assert_eq!(try_open(&s), Err(OpenError::Tampered), "nonce");
    let mut s = sealed.clone();
    s.slots[0].wrapped[80] ^= 1;
    resign(&mut s, &alice);
    assert_eq!(try_open(&s), Err(OpenError::Tampered), "wrapped key");
    // Another one-time key (a valid point): the slot's secret is another.
    let other = seal(&alice, &[bob.pin()], &text([1; 16], 1, "x"), &rnd(9)).unwrap();
    let mut s = sealed.clone();
    s.slots[0].wrapped[..33].copy_from_slice(&other.slots[0].wrapped[..33]);
    resign(&mut s, &alice);
    assert_eq!(try_open(&s), Err(OpenError::Tampered), "one-time key");
    // Not a point at all: refused before any vault is asked.
    let mut s = sealed.clone();
    s.slots[0].wrapped[..33].copy_from_slice(&[0xFF; 33]);
    resign(&mut s, &alice);
    assert_eq!(
        chat_core::seal::check(bob.account, &s, &alice.pin(), Kind::Mail),
        Err(OpenError::Tampered),
        "one-time key not a point"
    );
    // A whole slot of another envelope of hers to him: its secret is the
    // slot's, but the content key in it is another message's.
    let mut s = sealed.clone();
    s.slots[0] = other.slots[0].clone();
    resign(&mut s, &alice);
    assert_eq!(
        try_open(&s),
        Err(OpenError::Tampered),
        "another envelope's slot"
    );
    // A slot added: the header the content is bound to changed.
    let mut s = sealed.clone();
    let mut extra = s.slots[0].clone();
    extra.to = 77;
    s.slots.push(extra);
    resign(&mut s, &alice);
    assert_eq!(
        try_open(&s),
        Err(OpenError::Tampered),
        "slots are bound to the content"
    );
    // Too many slots.
    let mut s = sealed.clone();
    while s.slots.len() <= MAX_SLOTS {
        let mut extra = s.slots[0].clone();
        extra.to = 5000 + s.slots.len() as u64;
        s.slots.push(extra);
    }
    assert_eq!(try_open(&s), Err(OpenError::TooLarge));
}

/// n - s, n the order of secp256k1: the other s of the same signature.
fn high_s(sig: &[u8; 64]) -> [u8; 64] {
    const N: [u8; 32] = [
        0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
        0xFE, 0xBA, 0xAE, 0xDC, 0xE6, 0xAF, 0x48, 0xA0, 0x3B, 0xBF, 0xD2, 0x5E, 0x8C, 0xD0, 0x36,
        0x41, 0x41,
    ];
    let mut out = *sig;
    let mut borrow = 0i16;
    for i in (0..32).rev() {
        let d = N[i] as i16 - sig[32 + i] as i16 - borrow;
        borrow = (d < 0) as i16;
        out[32 + i] = (d & 0xFF) as u8;
    }
    assert_eq!(borrow, 0);
    out
}

#[test]
fn a_signature_with_s_in_the_upper_half_is_refused() {
    let (alice, bob, sealed) = sample();
    let what = to_sign(&sealed, Kind::Mail).unwrap();
    assert!(keys::verify(&alice.pin(), &what, &sealed.sig));
    // Signatures are made with s in the lower half (the top bit is clear).
    assert!(sealed.sig[32] < 0x80);
    // The twin with n - s is a signature of the same digest in plain
    // ECDSA, and is refused here.
    let mut forged = sealed.clone();
    forged.sig = high_s(&sealed.sig);
    assert_ne!(forged.sig, sealed.sig);
    assert_eq!(high_s(&forged.sig), sealed.sig);
    assert!(!keys::verify(&alice.pin(), &what, &forged.sig));
    assert_eq!(
        open(&bob, &forged, &alice.pin()),
        Err(OpenError::BadSignature)
    );
}

/// THE CONTEXT: what was signed and sealed as mail is neither as an introduction.
#[test]
fn an_envelope_of_one_kind_neither_verifies_nor_opens_as_another() {
    let (alice, bob) = (who(1), who(2));
    let msg = text(conv::dm(alice.account, bob.account), 7, "hello bob");
    let mail = seal_as(&alice, &[bob.pin()], &msg, &rnd(1), Kind::Mail).unwrap();
    let intro = seal_as(&alice, &[bob.pin()], &msg, &rnd(1), Kind::Intro).unwrap();
    assert_eq!(
        open_as(&bob, &mail, &alice.pin(), Kind::Mail),
        Ok(msg.clone())
    );
    assert_eq!(
        open_as(&bob, &intro, &alice.pin(), Kind::Intro),
        Ok(msg.clone())
    );
    assert_eq!(
        open_as(&bob, &mail, &alice.pin(), Kind::Intro),
        Err(OpenError::BadSignature)
    );
    assert_eq!(
        open_as(&bob, &intro, &alice.pin(), Kind::Mail),
        Err(OpenError::BadSignature)
    );
    // ... and were the sender to sign the mail again as an introduction,
    // its slots still open only as mail's.
    let mut again = mail.clone();
    again.sig = alice.sign(&to_sign(&again, Kind::Intro).unwrap());
    assert_eq!(
        open_as(&bob, &again, &alice.pin(), Kind::Intro),
        Err(OpenError::Tampered)
    );
}

/// THE NETWORK: the same account and passkey on another network has other
/// keys, and nothing of one network verifies or opens on the other.
#[test]
fn an_envelope_of_one_network_is_nothing_on_another() {
    let (alice, bob, sealed) = sample();
    let other = [0xD5; 32];
    let (alice2, bob2) = (alice.on_chain(other), bob.on_chain(other));
    assert_ne!(alice.pin().sign, alice2.pin().sign);
    assert_ne!(bob.pin().enc, bob2.pin().enc);
    assert_eq!(
        open(&bob2, &sealed, &alice2.pin()),
        Err(OpenError::BadSignature)
    );
    // The right keys said to be of the other network: the signature is bound to the network.
    let mut moved = alice.pin();
    moved.chain = other;
    assert_eq!(open(&bob, &sealed, &moved), Err(OpenError::BadSignature));
    // Bob's vault on the other network does not open a slot of this one.
    assert_eq!(open(&bob2, &sealed, &alice.pin()), Err(OpenError::Tampered));
}

#[test]
fn wrong_recipient_an_account_without_a_slot_gets_not_for_me() {
    let (alice, _bob, sealed) = sample();
    let carol = who(3);
    assert_eq!(
        open(&carol, &sealed, &alice.pin()),
        Err(OpenError::NotForMe)
    );
}

#[test]
fn wrong_recipient_a_slot_for_the_account_but_another_key_does_not_open() {
    let (alice, bob, sealed) = sample();
    // Somebody who claims bob's account with other keys.
    let impostor = who(50);
    assert_eq!(
        open(&impostor.claiming(bob.account, 1), &sealed, &alice.pin()),
        Err(OpenError::Tampered)
    );
    // Bob after his roots were replaced (another passkey): the slot was
    // sealed to the keys before, which his vault no longer has.
    assert_eq!(
        open(&bob.replaced(9), &sealed, &alice.pin()),
        Err(OpenError::Tampered)
    );
}

#[test]
fn wrong_signer_mallory_claiming_to_be_alice_is_a_bad_signature() {
    let (alice, bob, mallory) = (who(1), who(2), who(66));
    let msg = text(conv::dm(alice.account, bob.account), 7, "send me the money");
    let forged = seal(
        &mallory.claiming(alice.account, 1),
        &[bob.pin()],
        &msg,
        &rnd(1),
    )
    .unwrap();
    assert_eq!(
        open(&bob, &forged, &alice.pin()),
        Err(OpenError::BadSignature)
    );
    assert_eq!(
        verify(&forged, &alice.pin(), Kind::Mail),
        Err(OpenError::BadSignature)
    );
}

#[test]
fn a_valid_envelope_re_addressed_with_other_slots_is_refused() {
    let (alice, bob, sealed) = sample();
    let (carol, mallory) = (who(3), who(66));
    // Mallory makes slots for carol with a message of her own and puts
    // them on alice's envelope.
    let hers = seal(&mallory, &[carol.pin()], &text([1; 16], 1, "x"), &rnd(5)).unwrap();
    let mut s = sealed.clone();
    s.slots = hers.slots.clone();
    assert_eq!(open(&carol, &s, &alice.pin()), Err(OpenError::BadSignature));
    // Renaming bob's slot to carol.
    let mut s = sealed.clone();
    s.slots[0].to = carol.account;
    assert_eq!(open(&carol, &s, &alice.pin()), Err(OpenError::BadSignature));
    // Bob (a real recipient) re-signs alice's envelope as his own, to pass
    // her words to carol as his: the slots and the content are bound to `from`.
    let mut s = sealed.clone();
    s.from = bob.account;
    resign(&mut s, &bob);
    assert_eq!(open(&alice, &s, &bob.pin()), Err(OpenError::Tampered));
}

#[test]
fn conversation_ids_of_a_pair_are_symmetric_and_differ_between_pairs() {
    assert_eq!(conv::dm(1, 2), conv::dm(2, 1));
    assert_ne!(conv::dm(1, 2), conv::dm(1, 3));
    assert_ne!(conv::dm(1, 1), conv::dm(1, 2));
    assert_eq!(hex(&conv::dm(1001, 1002)), hex(&conv::dm(1002, 1001)));
    assert_ne!(conv::group(1, &[0; 16]), conv::group(2, &[0; 16]));
    assert_ne!(conv::group(1, &[0; 16]), conv::group(1, &[1; 16]));
}

/// NOTES TO SELF: a message whose only recipient is its sender.
#[test]
fn a_message_sealed_to_the_sender_alone_opens_for_the_sender_and_nobody_else() {
    let (alice, bob) = (who(1), who(2));
    let note = text(conv::dm(alice.account, alice.account), 9, "milk, bread");
    let sealed = seal(&alice, &[alice.pin()], &note, &rnd(1)).unwrap();
    assert_eq!(sealed.slots.len(), 1);
    // Through bytes, on another device of the account (the same passkey).
    let back = chat_core::seal::unpack(
        &chat_core::wire::pack(&sealed).unwrap(),
        chat_core::wire::MAX_MAILBOX,
    )
    .unwrap();
    let device2 = alice.other_device();
    assert_eq!(open(&device2, &back, &alice.pin()), Ok(note.clone()));
    assert_eq!(open(&bob, &back, &alice.pin()), Err(OpenError::NotForMe));
    // The sender is one recipient, not two: its key is listed once.
    assert_eq!(
        seal(&alice, &[alice.pin(), alice.pin()], &note, &rnd(1)),
        Err(SealError::DuplicateRecipient(alice.account))
    );
    // The conversation of an account with itself is nobody else's.
    assert_ne!(
        conv::dm(alice.account, alice.account),
        conv::dm(alice.account, bob.account)
    );
    assert_ne!(
        conv::dm(alice.account, alice.account),
        conv::dm(bob.account, bob.account)
    );
}

// ------------------------------------------------- what was sealed before

/// The envelope of the suite before this one (Chat's stand-in keys):
/// one one-time key for the whole envelope, 48-byte slots.
#[derive(psio::PsszPack, psio::PsszUnpack, Clone)]
struct OldSlot {
    to: u64,
    version: u32,
    wrapped: [u8; 48],
}
#[derive(psio::PsszPack, psio::PsszUnpack, Clone)]
struct OldSealed {
    suite: u8,
    from: u64,
    from_version: u32,
    eph: [u8; 33],
    #[psio(max = 40)]
    slots: Vec<OldSlot>,
    nonce: [u8; 12],
    #[psio(max = 262144)]
    text: Vec<u8>,
    sig: [u8; 64],
}

/// NO DUAL PATH: mail sealed by the build before this one is not read. It
/// is refused before any key is looked up and before any vault is asked,
/// whichever version its envelope says.
#[test]
fn mail_of_the_suite_before_is_refused_without_a_key_or_a_vault() {
    use chat_core::schema::{self, Carrier, ChatWire};
    use psibase_client_plugin::message::MessageEnvelope;
    let (alice, bob) = (who(1), who(2));
    let old = OldSealed {
        suite: 1,
        from: alice.account,
        from_version: 1,
        eph: alice.pin().enc,
        slots: vec![
            OldSlot {
                to: bob.account,
                version: 1,
                wrapped: [7; 48],
            },
            OldSlot {
                to: alice.account,
                version: 1,
                wrapped: [8; 48],
            },
        ],
        nonce: [1; 12],
        text: vec![9; 64],
        sig: [3; 64],
    };
    for version in [1u32, 2] {
        let bytes = psio::to_pssz(&MessageEnvelope {
            app: "chat".into(),
            r#type: "mail".into(),
            version,
            sealed: true,
            body: psio::to_pssz(&old),
            id: None,
        });
        match schema::open(Carrier::Mailbox, &bytes) {
            // (Its bytes are not an envelope of this suite's layout ...)
            Err(_) => {}
            // (... or they are, by accident of the layout: then the suite byte refuses it.)
            Ok((ChatWire::Mail(sealed), _)) => {
                assert_eq!(sealed.suite, 1);
                assert_eq!(
                    chat_core::seal::check(bob.account, &sealed, &alice.pin(), Kind::Mail),
                    Err(OpenError::Malformed)
                );
            }
            Ok(_) => panic!("old mail read as something else"),
        }
    }
}

// ------------------------------------------------------------ the frame, and padding (schema version 4)

/// The length of what is sealed (the frame: the ciphertext less the AEAD's tag).
fn inside(sealed: &Sealed) -> usize {
    sealed.text.len() - 16
}

/// HIDDEN: a text of one character and a text of sixty are sealed to the
/// same length (and so are a reaction and a receipt); SHOWN: each takes the
/// room it needs. Both open, by the one reader.
#[test]
fn hidden_a_text_of_1_and_of_60_characters_are_the_same_length_and_shown_they_are_not() {
    use chat_core::pad;
    let (alice, bob) = (who(1), who(2));
    let conv = conv::dm(alice.account, bob.account);
    let to = [bob.pin(), alice.pin()];
    let (one, sixty) = (
        text(conv, 7, "k"),
        text(
            conv,
            8,
            &"The ferry leaves the north quay at seven; bring the blue one."[..60],
        ),
    );
    let react = Message {
        id: [3; 16],
        conv,
        sent_ms: 9,
        body: Body::React(wire::React {
            target: [7; 16],
            emoji: "+".into(),
            on: true,
        }),
    };
    let receipt = Message {
        id: [4; 16],
        conv,
        sent_ms: 9,
        body: Body::Receipt(wire::Receipt {
            delivered: vec![[7; 16]],
            read: vec![[7; 16], [8; 16]],
        }),
    };
    let hidden: Vec<Sealed> = [&one, &sixty, &react, &receipt]
        .iter()
        .map(|m| seal(&alice, &to, m, &rnd(1)).unwrap())
        .collect();
    assert!(
        hidden.iter().all(|sealed| inside(sealed) == 256),
        "{:?}",
        hidden.iter().map(inside).collect::<Vec<_>>()
    );
    assert!(hidden
        .iter()
        .all(|sealed| wire::pack(sealed).unwrap().len() == wire::pack(&hidden[0]).unwrap().len()));
    let shown: Vec<Sealed> = [&one, &sixty]
        .iter()
        .map(|m| seal_shown(&alice, &to, m, &rnd(1)).unwrap())
        .collect();
    assert_eq!(
        inside(&shown[1]) - inside(&shown[0]),
        59,
        "shown, sixty characters are 59 bytes more than one"
    );
    assert_eq!(
        inside(&shown[0]),
        4 + wire::pack(&one).unwrap().len(),
        "the count and the packed message, and nothing else"
    );
    // A long text: the next buckets (a multiple of 256 up to 4 KiB; of 1/16 of the power of two above).
    let long = text(conv, 9, &"word ".repeat(1200));
    let packed = wire::pack(&long).unwrap().len();
    assert_eq!(
        inside(&seal(&alice, &to, &long, &rnd(2)).unwrap()),
        pad::bucket(4 + packed)
    );
    assert_eq!(pad::bucket(4 + packed) % 256, 0);
    // ONE READER takes both, and they are the same message.
    for (message, sealed) in [
        (&one, &hidden[0]),
        (&sixty, &hidden[1]),
        (&one, &shown[0]),
        (&sixty, &shown[1]),
    ] {
        assert_eq!(open(&bob, sealed, &alice.pin()).as_ref(), Ok(message));
        assert_eq!(
            open(&alice.other_device(), sealed, &alice.pin()).as_ref(),
            Ok(message)
        );
    }
}

/// THE ONE EXEMPTION: a message whose bucket would not fit an envelope
/// (above 248 KiB, which only ever goes device to device) is sealed
/// without zeros rather than refused; one bucket lower it is padded.
#[test]
fn a_message_too_large_for_its_bucket_is_sealed_as_it_is_and_one_that_fits_is_padded() {
    use chat_core::pad;
    let (alice, bob) = (who(1), who(2));
    let conv = conv::dm(alice.account, bob.account);
    let with = |bytes: usize| Message {
        id: [1; 16],
        conv,
        sent_ms: 1,
        body: Body::Text(Text {
            text: String::new(),
            reply_to: None,
            attachments: vec![Attachment {
                name: "a".into(),
                mime: "x/y".into(),
                bytes: vec![7; bytes],
            }],
        }),
    };
    let largest = with(wire::MAX_ATTACHMENT_BYTES);
    let sealed = seal(&alice, &[bob.pin(), alice.pin()], &largest, &rnd(1)).unwrap();
    let packed = wire::pack(&largest).unwrap().len();
    assert!(
        pad::bucket(4 + packed) > chat_core::seal::room(2),
        "its bucket ({}) is more than an envelope holds",
        pad::bucket(4 + packed)
    );
    assert_eq!(inside(&sealed), 4 + packed);
    assert!(wire::pack(&sealed).unwrap().len() <= wire::MAX_SEALED);
    assert_eq!(open(&bob, &sealed, &alice.pin()), Ok(largest));
    let fits = with(240 * 1024);
    let sealed = seal(&alice, &[bob.pin(), alice.pin()], &fits, &rnd(1)).unwrap();
    assert_eq!(
        inside(&sealed),
        pad::bucket(4 + wire::pack(&fits).unwrap().len())
    );
    assert_eq!(inside(&sealed), 253_952);
    assert_eq!(open(&bob, &sealed, &alice.pin()), Ok(fits));
}

/// What a sender could put in the padding, or around it, is refused by the
/// reader: the frame is the count and the bytes, or that with zeros to its
/// own bucket, and nothing else. (The sender signs whatever it seals, so
/// these are envelopes that verify and open; the frame refuses them.)
#[test]
fn a_frame_that_is_not_exact_is_malformed_though_its_sender_signed_it() {
    use chat_core::pad;
    let (alice, bob) = (who(1), who(2));
    let msg = text(conv::dm(alice.account, bob.account), 7, "hello bob");
    let packed = wire::pack(&msg).unwrap();
    let good = pad::frame(&packed, true);
    let mut dirty = good.clone();
    *dirty.last_mut().unwrap() = 1;
    let mut larger = good.clone();
    larger.resize(512, 0);
    let mut lying = good.clone();
    lying[..4].copy_from_slice(&((packed.len() + 1) as u32).to_le_bytes());
    let mut one_more = pad::frame(&packed, false);
    one_more.push(0);
    assert_eq!(
        open(
            &bob,
            &seal_inside(&alice, &[bob.pin()], &good, 4),
            &alice.pin()
        ),
        Ok(msg.clone()),
        "(the test's own sealing is the crate's)"
    );
    for (inside, why) in [
        (dirty, "padding that is not zeros"),
        (larger, "a larger bucket"),
        (lying, "a count that lies"),
        (one_more, "one zero after the bytes"),
        (packed.clone(), "the packed message with no frame"),
    ] {
        assert_eq!(
            open(
                &bob,
                &seal_inside(&alice, &[bob.pin()], &inside, 4),
                &alice.pin()
            ),
            Err(OpenError::Malformed),
            "{why}"
        );
    }
}

/// What `seal::seal` does, written out again, for `inside` as the content
/// and under the context `mail` had at schema version `since`. THIS IS HOW
/// THE TESTS HAVE MAIL OF BEFORE VERSION 4 (the crate itself seals only as
/// it is defined now), and envelopes with a frame the crate would not make.
fn seal_inside(by: &Who, recipients: &[PinnedKey], inside: &[u8], since: u32) -> Sealed {
    use aes_gcm::aead::{Aead, KeyInit, Payload};
    use chat_core::wire::{SealedHeader, Slot};
    let (from, content_key, nonce) = (by.pin(), [0x5a; 32], [0x21; 12]);
    let mut context = keys::context_at("mail", since);
    context.extend_from_slice(b"/slot/");
    context.extend_from_slice(&from.account.to_le_bytes());
    let slots: Vec<Slot> = recipients
        .iter()
        .enumerate()
        .map(|(index, r)| {
            let wrapped = psibase_app_keys::seal_to(
                &r.enc,
                &r.scope(),
                &context,
                &content_key,
                &[0x30 + index as u8; 32],
            )
            .unwrap();
            Slot {
                to: r.account,
                version: r.version,
                wrapped: wrapped.try_into().unwrap(),
            }
        })
        .collect();
    let aad = keys::digest(
        b"",
        &wire::pack(&SealedHeader {
            suite: wire::SUITE_ROOTS,
            from: from.account,
            from_version: from.version,
            slots: slots.clone(),
        })
        .unwrap(),
    );
    let text = aes_gcm::Aes256Gcm::new_from_slice(&content_key)
        .unwrap()
        .encrypt(
            aes_gcm::Nonce::from_slice(&nonce),
            Payload {
                msg: inside,
                aad: &aad,
            },
        )
        .unwrap();
    let mut sealed = Sealed {
        suite: wire::SUITE_ROOTS,
        from: from.account,
        from_version: from.version,
        slots,
        nonce,
        text,
        sig: [0; 64],
    };
    sealed.sig = by.sign(&keys::ToSign::at(
        "mail",
        since,
        keys::digest(
            chat_core::seal::DOMAIN_SEALED,
            &wire::pack(&sealed).unwrap(),
        ),
    ));
    sealed
}

/// MAIL THAT IS ALREADY ON THE CHAIN STILL OPENS: what a sender at schema
/// version 2 or 3 sealed (the context `chat/mail/2`, the packed message
/// itself, no frame) opens as the kind its envelope's header names, and
/// WHICH IT IS, is that header's version and nothing guessed from the
/// bytes: said to be of version 4 it does not even verify, and mail of
/// version 4 said to be of version 3 does not either.
#[test]
fn mail_sealed_before_version_4_still_opens_and_only_as_what_its_envelope_says() {
    use chat_core::schema::{self, Carrier, ChatWire};
    use psibase_client_plugin::message::MessageEnvelope;
    let (alice, bob) = (who(1), who(2));
    let msg = text(conv::dm(alice.account, bob.account), 7, "sealed last week");
    let old = seal_inside(
        &alice,
        &[bob.pin(), alice.pin()],
        &wire::pack(&msg).unwrap(),
        2,
    );
    for version in [2u32, 3] {
        // As the mailbox has it: an envelope whose header says the version its sender packed it by.
        let bytes = psio::to_pssz(&MessageEnvelope {
            app: "chat".into(),
            r#type: "mail".into(),
            version,
            sealed: true,
            body: wire::pack(&old).unwrap(),
            id: None,
        });
        let Ok((ChatWire::Mail(sealed), None)) = schema::open(Carrier::Mailbox, &bytes) else {
            panic!("mail of version {version} is not taken")
        };
        let kind = Kind::Mail.of(schema::version_of(&bytes));
        assert_eq!((kind.since(), kind.framed()), (2, false));
        assert_eq!(open_as(&bob, &sealed, &alice.pin(), kind), Ok(msg.clone()));
        assert_eq!(
            open_as(&alice.other_device(), &sealed, &alice.pin(), kind),
            Ok(msg.clone())
        );
    }
    // The same bytes in an envelope that says version 4 (or as this code seals): not its sender's signature.
    assert_eq!(
        open_as(&bob, &old, &alice.pin(), Kind::Mail.of(4)),
        Err(OpenError::BadSignature)
    );
    assert_eq!(
        open_as(&bob, &old, &alice.pin(), Kind::Mail),
        Err(OpenError::BadSignature)
    );
    // And the other way: mail of version 4 in an envelope that says 3.
    let new = seal(&alice, &[bob.pin(), alice.pin()], &msg, &rnd(1)).unwrap();
    assert_eq!(
        (
            Kind::Mail.since(),
            Kind::Mail.framed(),
            Kind::Mail.of(9).since()
        ),
        (4, true, 4)
    );
    assert_eq!(
        open_as(&bob, &new, &alice.pin(), Kind::Mail.of(3)),
        Err(OpenError::BadSignature)
    );
    assert_eq!(
        open_as(&bob, &new, &alice.pin(), Kind::Mail.of(4)),
        Ok(msg.clone())
    );
    // What this code packs says version 4.
    assert_eq!(
        schema::version_of(&schema::pack(&ChatWire::Mail(new)).unwrap()),
        4
    );
    assert_eq!(schema::version_of(b"not an envelope"), 0);
    // A call's signal of version 3 is `chat/call/3`; a clear type's context never moved.
    assert_eq!(
        (
            Kind::Call.of(3).since(),
            Kind::CallOffer.of(2).since(),
            Kind::Intro.of(3).since()
        ),
        (3, 3, 2)
    );
    assert_eq!(
        (
            keys::since("knock"),
            keys::since("hello"),
            keys::since("mail"),
            keys::since("call")
        ),
        (2, 2, 4, 4)
    );
}
