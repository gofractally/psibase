mod common;
use chat_core::conv;
use chat_core::keys::{verify_digest, Identity};
use chat_core::seal::{open, seal, signed_digest, unpack, verify, OpenError, SealError};
use chat_core::wire::{self, Attachment, Body, Sealed, Text, MAX_MAILBOX, MAX_SLOTS};
use common::*;

fn resign(sealed: &mut Sealed, by: &Identity) {
    sealed.sig = by.sign_digest(&signed_digest(sealed).unwrap());
}

#[test]
fn a_message_to_one_account_round_trips_through_bytes() {
    let (alice, bob) = (who(1), who(2));
    let msg = text(conv::dm(alice.account, bob.account), 7, "hello bob");
    let sealed = seal(
        &alice.id,
        alice.account,
        1,
        &[bob.pin(), alice.pin()],
        &msg,
        &rnd(1),
    )
    .unwrap();
    let bytes = wire::pack(&sealed).unwrap();
    let back = unpack(&bytes, MAX_MAILBOX).unwrap();
    assert_eq!(back, sealed);
    assert_eq!(open(&bob.id, bob.account, 1, &back, &alice.pin()), Ok(msg));
}

#[test]
fn the_senders_own_slot_opens_with_the_same_identity() {
    let (alice, bob) = (who(1), who(2));
    let msg = text(
        conv::dm(alice.account, bob.account),
        7,
        "for my other devices too",
    );
    let sealed = seal(
        &alice.id,
        alice.account,
        1,
        &[bob.pin(), alice.pin()],
        &msg,
        &rnd(1),
    )
    .unwrap();
    // Another device of alice: the same seed, so the same keys.
    let device2 = Identity::from_seed(&[1; 32], CHAIN);
    assert_eq!(
        open(&device2, alice.account, 1, &sealed, &alice.pin()),
        Ok(msg)
    );
}

#[test]
fn a_message_to_32_recipients_opens_for_each_and_for_nobody_else() {
    let people: Vec<Who> = (1..=32).map(who).collect();
    let pins: Vec<_> = people.iter().map(|p| p.pin()).collect();
    let msg = text([9; 16], 3, "to the whole group");
    let sealed = seal(&people[0].id, people[0].account, 1, &pins, &msg, &rnd(2)).unwrap();
    assert_eq!(sealed.slots.len(), 32);
    for p in &people {
        assert_eq!(
            open(&p.id, p.account, 1, &sealed, &pins[0]),
            Ok(msg.clone())
        );
    }
    let outsider = who(99);
    assert_eq!(
        open(&outsider.id, outsider.account, 1, &sealed, &pins[0]),
        Err(OpenError::NotForMe)
    );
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
    let sealed = seal(&alice.id, alice.account, 1, &[bob.pin()], &msg, &rnd(1)).unwrap();
    let bytes = wire::pack(&sealed).unwrap();
    assert_eq!(unpack(&bytes, MAX_MAILBOX), Err(OpenError::TooLarge));
    let back = unpack(&bytes, wire::MAX_SEALED).unwrap();
    assert_eq!(open(&bob.id, bob.account, 1, &back, &alice.pin()), Ok(msg));
}

#[test]
fn seal_refuses_no_recipient_too_many_a_repeated_one_a_bad_key_and_an_oversize_message() {
    let alice = who(1);
    let msg = text([9; 16], 3, "x");
    assert_eq!(
        seal(&alice.id, alice.account, 1, &[], &msg, &rnd(1)),
        Err(SealError::NoRecipients)
    );
    let many: Vec<_> = (0..=MAX_SLOTS as u8).map(|n| who(n + 1).pin()).collect();
    assert_eq!(
        seal(&alice.id, alice.account, 1, &many, &msg, &rnd(1)),
        Err(SealError::TooManyRecipients)
    );
    assert_eq!(
        seal(
            &alice.id,
            alice.account,
            1,
            &[alice.pin(), alice.pin()],
            &msg,
            &rnd(1)
        ),
        Err(SealError::DuplicateRecipient(alice.account))
    );
    let mut bad = who(2).pin();
    bad.enc = [7; 33];
    assert_eq!(
        seal(&alice.id, alice.account, 1, &[bad], &msg, &rnd(1)),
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
        seal(&alice.id, alice.account, 1, &[alice.pin()], &big, &rnd(1)),
        Err(SealError::TooLarge)
    );
}

#[test]
fn fresh_random_gives_a_fresh_ephemeral_key_nonce_and_ciphertext_and_sealing_is_deterministic_in_its_inputs(
) {
    let (alice, bob) = (who(1), who(2));
    let msg = text(conv::dm(alice.account, bob.account), 7, "same text");
    let a = seal(&alice.id, alice.account, 1, &[bob.pin()], &msg, &rnd(1)).unwrap();
    let b = seal(&alice.id, alice.account, 1, &[bob.pin()], &msg, &rnd(2)).unwrap();
    let a2 = seal(&alice.id, alice.account, 1, &[bob.pin()], &msg, &rnd(1)).unwrap();
    assert_eq!(a, a2);
    assert_ne!(a.eph, b.eph);
    assert_ne!(a.nonce, b.nonce);
    assert_ne!(a.text, b.text);
    assert_ne!(a.slots[0].wrapped, b.slots[0].wrapped);
    // The same random with another message does not repeat the keys.
    let other = text(conv::dm(alice.account, bob.account), 8, "other text");
    let c = seal(&alice.id, alice.account, 1, &[bob.pin()], &other, &rnd(1)).unwrap();
    assert_ne!(a.eph, c.eph);
    assert_ne!(a.nonce, c.nonce);
}

fn sample() -> (Who, Who, Sealed) {
    let (alice, bob) = (who(1), who(2));
    let msg = text(conv::dm(alice.account, bob.account), 7, "hello bob");
    let sealed = seal(
        &alice.id,
        alice.account,
        1,
        &[bob.pin(), alice.pin()],
        &msg,
        &rnd(1),
    )
    .unwrap();
    (alice, bob, sealed)
}

#[test]
fn tamper_any_flipped_byte_of_any_field_is_a_bad_signature() {
    let (alice, bob, sealed) = sample();
    let try_open = |s: &Sealed| open(&bob.id, bob.account, 1, s, &alice.pin());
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
    s.eph[5] ^= 1;
    assert_eq!(try_open(&s), Err(OpenError::BadSignature), "eph");
    let mut s = sealed.clone();
    s.slots[0].wrapped[0] ^= 1;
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
    s.suite = 2;
    assert_eq!(try_open(&s), Err(OpenError::Malformed), "suite");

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
    assert_eq!(
        open(&bob.id, bob.account, 1, &s, &carol.pin()),
        Err(OpenError::BadSignature)
    );
    // ... and a caller that passes the wrong pin gets nothing either.
    assert_eq!(
        open(&bob.id, bob.account, 1, &s, &alice.pin()),
        Err(OpenError::BadSignature)
    );
    // `from_version` changed: not the pinned version, whatever the signature.
    let mut s = sealed.clone();
    s.from_version = 2;
    assert_eq!(
        open(&bob.id, bob.account, 1, &s, &alice.pin()),
        Err(OpenError::WrongKeyVersion)
    );
    // The receiver pinned version 2 with the same keys: then the signature decides.
    let mut pin2 = alice.pin();
    pin2.version = 2;
    assert_eq!(
        open(&bob.id, bob.account, 1, &s, &pin2),
        Err(OpenError::BadSignature)
    );
}

#[test]
fn tamper_by_the_sender_itself_is_caught_by_the_aead_not_only_the_signature() {
    // The sender signs whatever it likes: each binding below holds without
    // the signature's help.
    let (alice, bob, sealed) = sample();
    let try_open = |s: &Sealed| open(&bob.id, bob.account, 1, s, &alice.pin());

    let mut s = sealed.clone();
    s.text[0] ^= 1;
    resign(&mut s, &alice.id);
    assert_eq!(try_open(&s), Err(OpenError::Tampered), "text");
    let mut s = sealed.clone();
    s.nonce[0] ^= 1;
    resign(&mut s, &alice.id);
    assert_eq!(try_open(&s), Err(OpenError::Tampered), "nonce");
    let mut s = sealed.clone();
    s.slots[0].wrapped[47] ^= 1;
    resign(&mut s, &alice.id);
    assert_eq!(try_open(&s), Err(OpenError::Tampered), "wrapped key");
    // Another ephemeral key (a valid point): the slot key is another.
    let other = seal(
        &alice.id,
        alice.account,
        1,
        &[bob.pin()],
        &text([1; 16], 1, "x"),
        &rnd(9),
    )
    .unwrap();
    let mut s = sealed.clone();
    s.eph = other.eph;
    resign(&mut s, &alice.id);
    assert_eq!(try_open(&s), Err(OpenError::Tampered), "eph");
    // Not a point at all.
    let mut s = sealed.clone();
    s.eph = [0xFF; 33];
    resign(&mut s, &alice.id);
    assert_eq!(try_open(&s), Err(OpenError::Malformed), "eph not a point");
    // A slot added: the header the content is bound to changed.
    let mut s = sealed.clone();
    let mut extra = s.slots[0].clone();
    extra.to = 77;
    s.slots.push(extra);
    resign(&mut s, &alice.id);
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

#[test]
fn a_signature_with_s_in_the_upper_half_is_refused() {
    use p256::ecdsa::Signature;
    let (alice, bob, sealed) = sample();
    let digest = signed_digest(&sealed).unwrap();
    assert!(verify_digest(&alice.pin().sign, &digest, &sealed.sig));
    let sig = Signature::from_slice(&sealed.sig).unwrap();
    assert!(
        sig.normalize_s().is_none(),
        "signatures are made with low s"
    );
    let (r, s) = (sig.r(), sig.s());
    let high = Signature::from_scalars(*r, -*s).unwrap();
    // The high-s twin is a valid ECDSA signature of the same digest...
    {
        use p256::ecdsa::signature::hazmat::PrehashVerifier;
        let key = p256::ecdsa::VerifyingKey::from_sec1_bytes(&alice.pin().sign).unwrap();
        assert!(key.verify_prehash(&digest, &high).is_ok());
    }
    // ... and is refused here.
    let mut forged = sealed.clone();
    forged.sig.copy_from_slice(&high.to_bytes());
    assert!(!verify_digest(&alice.pin().sign, &digest, &forged.sig));
    assert_eq!(
        open(&bob.id, bob.account, 1, &forged, &alice.pin()),
        Err(OpenError::BadSignature)
    );
}

#[test]
fn signatures_are_deterministic() {
    let alice = who(1);
    let d = [0x42; 32];
    assert_eq!(alice.id.sign_digest(&d), alice.id.sign_digest(&d));
    assert_ne!(alice.id.sign_digest(&d), alice.id.sign_digest(&[0x43; 32]));
}

#[test]
fn wrong_recipient_an_account_without_a_slot_gets_not_for_me() {
    let (alice, _bob, sealed) = sample();
    let carol = who(3);
    assert_eq!(
        open(&carol.id, carol.account, 1, &sealed, &alice.pin()),
        Err(OpenError::NotForMe)
    );
}

#[test]
fn wrong_recipient_a_slot_for_the_account_but_another_key_does_not_open() {
    let (alice, bob, sealed) = sample();
    // Somebody who claims bob's account with other keys.
    let impostor = who(50);
    assert_eq!(
        open(&impostor.id, bob.account, 1, &sealed, &alice.pin()),
        Err(OpenError::Tampered)
    );
    // Bob after he changed his keys: the slot is for version 1.
    assert_eq!(
        open(&bob.id, bob.account, 2, &sealed, &alice.pin()),
        Err(OpenError::WrongSlotVersion)
    );
}

#[test]
fn wrong_signer_mallory_claiming_to_be_alice_is_a_bad_signature() {
    let (alice, bob, mallory) = (who(1), who(2), who(66));
    let msg = text(conv::dm(alice.account, bob.account), 7, "send me the money");
    let forged = seal(&mallory.id, alice.account, 1, &[bob.pin()], &msg, &rnd(1)).unwrap();
    assert_eq!(
        open(&bob.id, bob.account, 1, &forged, &alice.pin()),
        Err(OpenError::BadSignature)
    );
    assert_eq!(verify(&forged, &alice.pin()), Err(OpenError::BadSignature));
}

#[test]
fn a_valid_envelope_re_addressed_with_other_slots_is_refused() {
    let (alice, bob, sealed) = sample();
    let (carol, mallory) = (who(3), who(66));
    // Mallory makes slots for carol with a message of her own and puts
    // them on alice's envelope.
    let hers = seal(
        &mallory.id,
        mallory.account,
        1,
        &[carol.pin()],
        &text([1; 16], 1, "x"),
        &rnd(5),
    )
    .unwrap();
    let mut s = sealed.clone();
    s.slots = hers.slots.clone();
    assert_eq!(
        open(&carol.id, carol.account, 1, &s, &alice.pin()),
        Err(OpenError::BadSignature)
    );
    // Renaming bob's slot to carol.
    let mut s = sealed.clone();
    s.slots[0].to = carol.account;
    assert_eq!(
        open(&carol.id, carol.account, 1, &s, &alice.pin()),
        Err(OpenError::BadSignature)
    );
    // Bob (a real recipient) re-signs alice's envelope as his own, to pass
    // her words to carol as his: the slots and the content are bound to `from`.
    let mut s = sealed.clone();
    s.from = bob.account;
    resign(&mut s, &bob.id);
    assert_eq!(
        open(&alice.id, alice.account, 1, &s, &bob.pin()),
        Err(OpenError::Tampered)
    );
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
    let sealed = seal(&alice.id, alice.account, 1, &[alice.pin()], &note, &rnd(1)).unwrap();
    assert_eq!(sealed.slots.len(), 1);
    // Through bytes, on another device of the account (the same seed).
    let back = chat_core::seal::unpack(
        &chat_core::wire::pack(&sealed).unwrap(),
        chat_core::wire::MAX_MAILBOX,
    )
    .unwrap();
    let device2 = Identity::from_seed(&[1; 32], CHAIN);
    assert_eq!(
        open(&device2, alice.account, 1, &back, &alice.pin()),
        Ok(note.clone())
    );
    assert_eq!(
        open(&bob.id, bob.account, 1, &back, &alice.pin()),
        Err(OpenError::NotForMe)
    );
    // The sender is one recipient, not two: its key is listed once.
    assert_eq!(
        seal(
            &alice.id,
            alice.account,
            1,
            &[alice.pin(), alice.pin()],
            &note,
            &rnd(1)
        ),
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
