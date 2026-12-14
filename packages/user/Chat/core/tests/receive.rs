mod common;
use chat_core::conv;
use chat_core::group::Group;
use chat_core::receive::{receive, Received, Reject};
use chat_core::seal::{seal, OpenError};
use chat_core::wire::{
    Body, Create, Entry, GroupOps, Intro, IntroWhat, Members, Message, Missed, Own, React, Sdp,
    What,
};
use common::*;

const SALT: [u8; 16] = [0x5A; 16];

fn msg(conv: [u8; 16], id: u8, body: Body) -> Message {
    Message {
        id: [id; 16],
        conv,
        sent_ms: 5,
        body,
    }
}

fn group_of(w: &World, admin: &Who, members: &[&Who]) -> Group {
    let mut g = Group::new(conv::group(admin.account, &SALT));
    let what = What::Create(Create {
        name: "g".into(),
        members: members.iter().map(|m| m.account).collect(),
        salt: SALT,
    });
    let op = g.make_op(&admin.id, admin.account, 1, 1, what);
    g.apply(&op, w.key_of()).unwrap();
    g
}

#[test]
fn a_direct_message_from_a_pinned_sender_is_accepted() {
    let (alice, bob) = (who(1), who(2));
    let w = World::knowing(&[&alice, &bob]);
    let m = text(conv::dm(alice.account, bob.account), 1, "hi");
    let sealed = seal(
        &alice.id,
        alice.account,
        1,
        &[bob.pin(), alice.pin()],
        &m,
        &rnd(1),
    )
    .unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Accepted(m.clone())
    );
    // A reaction, a receipt-like body and a missed call in the same conversation too.
    let r = msg(
        m.conv,
        2,
        Body::React(React {
            target: m.id,
            emoji: "👍".into(),
            on: true,
        }),
    );
    let sealed = seal(&alice.id, alice.account, 1, &[bob.pin()], &r, &rnd(2)).unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Accepted(r)
    );
    let r = msg(
        m.conv,
        3,
        Body::Missed(Missed {
            call: [8; 16],
            video: true,
        }),
    );
    let sealed = seal(&alice.id, alice.account, 1, &[bob.pin()], &r, &rnd(3)).unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Accepted(r)
    );
}

#[test]
fn replay_the_same_id_a_second_time_is_a_duplicate() {
    let (alice, bob) = (who(1), who(2));
    let w = World::knowing(&[&alice, &bob]);
    let m = text(conv::dm(alice.account, bob.account), 1, "hi");
    let sealed = seal(&alice.id, alice.account, 1, &[bob.pin()], &m, &rnd(1)).unwrap();
    let Received::Accepted(got) = receive(&bob.id, bob.account, 1, &sealed, &w) else {
        panic!()
    };
    w.seen.borrow_mut().insert((alice.account, got.id));
    // The same bytes again (mailbox after direct), and the same message sealed again.
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Duplicate
    );
    let again = seal(&alice.id, alice.account, 1, &[bob.pin()], &m, &rnd(2)).unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &again, &w),
        Received::Duplicate
    );
}

#[test]
fn another_sender_using_an_id_already_seen_does_not_hide_or_get_hidden() {
    let (alice, bob, carol) = (who(1), who(2), who(3));
    let w = World::knowing(&[&alice, &bob, &carol]);
    w.seen.borrow_mut().insert((carol.account, [1; 16]));
    let m = text(conv::dm(alice.account, bob.account), 1, "hi");
    let sealed = seal(&alice.id, alice.account, 1, &[bob.pin()], &m, &rnd(1)).unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Accepted(m)
    );
}

#[test]
fn a_direct_message_whose_conversation_is_not_the_pairs_is_rejected() {
    let (alice, bob, carol) = (who(1), who(2), who(3));
    let w = World::knowing(&[&alice, &bob, &carol]);
    // Alice writes to bob "in" the conversation of bob and carol.
    let m = text(conv::dm(bob.account, carol.account), 1, "carol says hi");
    let sealed = seal(&alice.id, alice.account, 1, &[bob.pin()], &m, &rnd(1)).unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Rejected(Reject::UnknownConversation)
    );
    // ... or in bob's notes to himself.
    let m = text(conv::dm(bob.account, bob.account), 1, "note");
    let sealed = seal(&alice.id, alice.account, 1, &[bob.pin()], &m, &rnd(1)).unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Rejected(Reject::UnknownConversation)
    );
}

#[test]
fn nothing_is_accepted_from_an_unpinned_sender_a_forger_or_for_another_account() {
    let (alice, bob, carol, mallory) = (who(1), who(2), who(3), who(66));
    let m = text(conv::dm(alice.account, bob.account), 1, "hi");
    let sealed = seal(&alice.id, alice.account, 1, &[bob.pin()], &m, &rnd(1)).unwrap();
    // Bob has not pinned alice.
    let w = World::knowing(&[&bob]);
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Rejected(Reject::UnknownSender)
    );
    let w = World::knowing(&[&alice, &bob, &carol]);
    // Mallory as alice.
    let forged = seal(&mallory.id, alice.account, 1, &[bob.pin()], &m, &rnd(1)).unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &forged, &w),
        Received::Rejected(Reject::Open(OpenError::BadSignature))
    );
    // Carol got hold of the bytes.
    assert_eq!(
        receive(&carol.id, carol.account, 1, &sealed, &w),
        Received::Rejected(Reject::Open(OpenError::NotForMe))
    );
    // Alice changed her keys: the envelope names version 2, the pin is 1.
    let v2 = seal(&alice.id, alice.account, 2, &[bob.pin()], &m, &rnd(1)).unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &v2, &w),
        Received::Rejected(Reject::Open(OpenError::WrongKeyVersion))
    );
}

#[test]
fn a_copy_of_my_own_message_from_another_device_is_accepted_in_the_conversation_it_was_sealed_to() {
    let (alice, bob, carol) = (who(1), who(2), who(3));
    let w = World::knowing(&[&alice, &bob, &carol]);
    let m = text(
        conv::dm(alice.account, bob.account),
        1,
        "sent from my phone",
    );
    let sealed = seal(
        &alice.id,
        alice.account,
        1,
        &[bob.pin(), alice.pin()],
        &m,
        &rnd(1),
    )
    .unwrap();
    assert_eq!(
        receive(&alice.id, alice.account, 1, &sealed, &w),
        Received::Accepted(m)
    );
    // A note to myself.
    let m = text(conv::dm(alice.account, alice.account), 2, "note");
    let sealed = seal(&alice.id, alice.account, 1, &[alice.pin()], &m, &rnd(1)).unwrap();
    assert_eq!(
        receive(&alice.id, alice.account, 1, &sealed, &w),
        Received::Accepted(m)
    );
    // Not in a conversation with somebody it was not sealed to.
    let m = text(conv::dm(alice.account, carol.account), 3, "x");
    let sealed = seal(
        &alice.id,
        alice.account,
        1,
        &[bob.pin(), alice.pin()],
        &m,
        &rnd(1),
    )
    .unwrap();
    assert_eq!(
        receive(&alice.id, alice.account, 1, &sealed, &w),
        Received::Rejected(Reject::UnknownConversation)
    );
}

#[test]
fn own_state_is_accepted_from_this_account_only() {
    let (alice, bob) = (who(1), who(2));
    let w = World::knowing(&[&alice, &bob]);
    let entry = Entry {
        key: "read/x".into(),
        value: vec![1],
        lamport: 1,
        device: [1; 16],
        deleted: false,
    };
    let own = |conv| {
        msg(
            conv,
            1,
            Body::Own(Own {
                entries: vec![entry.clone()],
            }),
        )
    };
    let me = conv::dm(alice.account, alice.account);
    let sealed = seal(
        &alice.id,
        alice.account,
        1,
        &[alice.pin()],
        &own(me),
        &rnd(1),
    )
    .unwrap();
    assert_eq!(
        receive(&alice.id, alice.account, 1, &sealed, &w),
        Received::Accepted(own(me))
    );
    // Bob sends alice "her" state: in her own conversation, or in theirs.
    for conv in [me, conv::dm(alice.account, bob.account)] {
        let sealed = seal(&bob.id, bob.account, 1, &[alice.pin()], &own(conv), &rnd(1)).unwrap();
        assert_eq!(
            receive(&alice.id, alice.account, 1, &sealed, &w),
            Received::Rejected(Reject::NotOwn)
        );
    }
    // Her own, outside her own conversation.
    let other = conv::dm(alice.account, bob.account);
    let sealed = seal(
        &alice.id,
        alice.account,
        1,
        &[alice.pin(), bob.pin()],
        &own(other),
        &rnd(1),
    )
    .unwrap();
    assert_eq!(
        receive(&alice.id, alice.account, 1, &sealed, &w),
        Received::Rejected(Reject::NotOwn)
    );
}

#[test]
fn an_introduction_is_accepted_from_its_account_and_to_oneself_only_from_oneself() {
    let (alice, bob) = (who(1), who(2));
    let w = World::knowing(&[&alice, &bob]);
    let intro = |conv, what| {
        msg(
            conv,
            1,
            Body::Intro(Intro {
                from_device: [1; 16],
                to_device: Some([2; 16]),
                cid: [3; 8],
                what,
            }),
        )
    };
    let offer = IntroWhat::Offer(Sdp { sdp: "v=0".into() });
    // Bob introduces a device to alice.
    let m = intro(conv::dm(alice.account, bob.account), offer.clone());
    let sealed = seal(&bob.id, bob.account, 1, &[alice.pin()], &m, &rnd(1)).unwrap();
    assert_eq!(
        receive(&alice.id, alice.account, 1, &sealed, &w),
        Received::Accepted(m)
    );
    // Alice's own devices find each other.
    let me = conv::dm(alice.account, alice.account);
    let m = intro(me, IntroWhat::Hello);
    let sealed = seal(&alice.id, alice.account, 1, &[alice.pin()], &m, &rnd(1)).unwrap();
    assert_eq!(
        receive(&alice.id, alice.account, 1, &sealed, &w),
        Received::Accepted(m)
    );
    // Bob poses as a device of alice's.
    let m = intro(me, offer);
    let sealed = seal(&bob.id, bob.account, 1, &[alice.pin()], &m, &rnd(1)).unwrap();
    assert_eq!(
        receive(&alice.id, alice.account, 1, &sealed, &w),
        Received::Rejected(Reject::WrongConversation)
    );
}

#[test]
fn a_group_message_is_accepted_from_a_member_and_rejected_from_a_removed_member_or_a_stranger() {
    let (alice, bob, carol, mallory) = (who(1), who(2), who(3), who(66));
    let mut w = World::knowing(&[&alice, &bob, &carol, &mallory]);
    let mut g = group_of(&w, &alice, &[&bob, &carol]);
    let gid = *g.id();
    w.groups.insert(gid, g.clone());

    let m = text(gid, 1, "from carol, a member");
    let sealed = seal(
        &carol.id,
        carol.account,
        1,
        &[alice.pin(), bob.pin(), carol.pin()],
        &m,
        &rnd(1),
    )
    .unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Accepted(m)
    );

    // A stranger who learned the group's id.
    let m = text(gid, 2, "from mallory");
    let sealed = seal(&mallory.id, mallory.account, 1, &[bob.pin()], &m, &rnd(1)).unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Rejected(Reject::NotMember)
    );

    // Alice removes carol; bob has applied it.
    let what = What::Remove(Members {
        members: vec![carol.account],
    });
    let op = g.make_op(&alice.id, alice.account, 1, 9, what);
    g.apply(&op, w.key_of()).unwrap();
    w.groups.insert(gid, g.clone());
    let m = text(gid, 3, "from carol, removed");
    let sealed = seal(
        &carol.id,
        carol.account,
        1,
        &[alice.pin(), bob.pin()],
        &m,
        &rnd(1),
    )
    .unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Rejected(Reject::NotMember)
    );
    // Her membership operations neither.
    let stale = Group::new(gid);
    let op = stale.make_op(&carol.id, carol.account, 1, 9, What::Leave);
    let m = msg(gid, 4, Body::Group(GroupOps { ops: vec![op] }));
    let sealed = seal(&carol.id, carol.account, 1, &[bob.pin()], &m, &rnd(1)).unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Rejected(Reject::NotMember)
    );
    // A group nobody told this device about.
    let m = text([0x77; 16], 5, "which group?");
    let sealed = seal(&alice.id, alice.account, 1, &[bob.pin()], &m, &rnd(1)).unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Rejected(Reject::UnknownConversation)
    );
}

#[test]
fn a_new_member_accepts_the_whole_log_from_a_member_and_not_a_log_the_sender_is_not_in() {
    let (alice, bob, dave, mallory) = (who(1), who(2), who(4), who(66));
    let everyone = World::knowing(&[&alice, &bob, &dave, &mallory]);
    let mut g = group_of(&everyone, &alice, &[&bob]);
    let op = g.make_op(
        &bob.id,
        bob.account,
        1,
        2,
        What::Add(Members {
            members: vec![dave.account],
        }),
    );
    g.apply(&op, everyone.key_of()).unwrap();

    // Dave knows nothing of the group. Bob sends him the whole log.
    let w = World::knowing(&[&alice, &bob, &dave, &mallory]);
    let m = msg(
        *g.id(),
        1,
        Body::Group(GroupOps {
            ops: g.log().to_vec(),
        }),
    );
    let sealed = seal(&bob.id, bob.account, 1, &[dave.pin()], &m, &rnd(1)).unwrap();
    assert_eq!(
        receive(&dave.id, dave.account, 1, &sealed, &w),
        Received::Accepted(m.clone())
    );

    // Mallory forwards the same (valid) log: she is not in it.
    let sealed = seal(&mallory.id, mallory.account, 1, &[dave.pin()], &m, &rnd(1)).unwrap();
    assert_eq!(
        receive(&dave.id, dave.account, 1, &sealed, &w),
        Received::Rejected(Reject::UnknownConversation)
    );
    // Only the tail of the log, to one who has none of it.
    let tail = msg(
        *g.id(),
        2,
        Body::Group(GroupOps {
            ops: g.log()[1..].to_vec(),
        }),
    );
    let sealed = seal(&bob.id, bob.account, 1, &[dave.pin()], &tail, &rnd(1)).unwrap();
    assert_eq!(
        receive(&dave.id, dave.account, 1, &sealed, &w),
        Received::Rejected(Reject::UnknownConversation)
    );
    // Operations of another group than the message's conversation, or none.
    let wrong = msg(
        [0x44; 16],
        3,
        Body::Group(GroupOps {
            ops: g.log().to_vec(),
        }),
    );
    let sealed = seal(&bob.id, bob.account, 1, &[dave.pin()], &wrong, &rnd(1)).unwrap();
    assert_eq!(
        receive(&dave.id, dave.account, 1, &sealed, &w),
        Received::Rejected(Reject::BadOps)
    );
    let none = msg(*g.id(), 4, Body::Group(GroupOps { ops: vec![] }));
    let sealed = seal(&bob.id, bob.account, 1, &[dave.pin()], &none, &rnd(1)).unwrap();
    assert_eq!(
        receive(&dave.id, dave.account, 1, &sealed, &w),
        Received::Rejected(Reject::BadOps)
    );
    // A log with a forged operation inside.
    let mut forged = g.log().to_vec();
    forged[1].sig[0] ^= 1;
    let m = msg(*g.id(), 5, Body::Group(GroupOps { ops: forged }));
    let sealed = seal(&bob.id, bob.account, 1, &[dave.pin()], &m, &rnd(1)).unwrap();
    assert_eq!(
        receive(&dave.id, dave.account, 1, &sealed, &w),
        Received::Rejected(Reject::UnknownConversation)
    );
}

/// NOTES TO SELF, as another device of the account receives them: the
/// rule "a message of my own account is accepted in dm(me, x) only when the
/// signed slots include x" with x = me.
#[test]
fn notes_to_self_are_accepted_from_my_own_account_only_and_only_where_they_were_sealed_to_me() {
    let (alice, bob) = (who(1), who(2));
    let w = World::knowing(&[&alice, &bob]);
    let notes = conv::dm(alice.account, alice.account);
    // Every kind of line of a conversation: a text, a reaction to it, a receipt-like body.
    let note = text(notes, 1, "call the dentist");
    let sealed = seal(&alice.id, alice.account, 1, &[alice.pin()], &note, &rnd(1)).unwrap();
    assert_eq!(
        receive(&alice.id, alice.account, 1, &sealed, &w),
        Received::Accepted(note.clone())
    );
    let react = msg(
        notes,
        2,
        Body::React(React {
            target: note.id,
            emoji: "✅".into(),
            on: true,
        }),
    );
    let sealed_react = seal(&alice.id, alice.account, 1, &[alice.pin()], &react, &rnd(2)).unwrap();
    assert_eq!(
        receive(&alice.id, alice.account, 1, &sealed_react, &w),
        Received::Accepted(react)
    );
    // A second copy is a duplicate.
    w.seen.borrow_mut().insert((alice.account, note.id));
    assert_eq!(
        receive(&alice.id, alice.account, 1, &sealed, &w),
        Received::Duplicate
    );

    // Bob cannot write into alice's notes: his envelope, sealed to her, is not of that conversation.
    let forged = text(notes, 3, "buy bob a present");
    let sealed = seal(&bob.id, bob.account, 1, &[alice.pin()], &forged, &rnd(3)).unwrap();
    assert_eq!(
        receive(&alice.id, alice.account, 1, &sealed, &w),
        Received::Rejected(Reject::UnknownConversation)
    );
    // ... nor by signing as himself an envelope that says it is from her.
    let mut lying = seal(&bob.id, bob.account, 1, &[alice.pin()], &forged, &rnd(4)).unwrap();
    lying.from = alice.account;
    assert_eq!(
        receive(&alice.id, alice.account, 1, &lying, &w),
        Received::Rejected(Reject::Open(OpenError::BadSignature))
    );
    // And her own notes are not sent to bob's device as a message of the two: it has no slot there.
    let sealed = seal(&alice.id, alice.account, 1, &[alice.pin()], &note, &rnd(5)).unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Rejected(Reject::Open(OpenError::NotForMe))
    );
    // A message she sealed to bob too, claiming the notes: bob's device refuses it (not the pair's conversation).
    let sealed = seal(
        &alice.id,
        alice.account,
        1,
        &[bob.pin(), alice.pin()],
        &text(notes, 6, "x"),
        &rnd(6),
    )
    .unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Rejected(Reject::UnknownConversation)
    );
}

/// A group of one: its creator's own messages are accepted by her other device once it has the log.
#[test]
fn a_message_in_a_group_of_one_is_accepted_from_its_only_member() {
    let (alice, bob) = (who(1), who(2));
    let mut w = World::knowing(&[&alice, &bob]);
    let g = group_of(&w, &alice, &[]);
    let id = *g.id();
    // The log itself, sealed to herself: a device that has no log yet takes it.
    let log = msg(
        id,
        1,
        Body::Group(GroupOps {
            ops: g.log().to_vec(),
        }),
    );
    let sealed = seal(&alice.id, alice.account, 1, &[alice.pin()], &log, &rnd(1)).unwrap();
    assert_eq!(
        receive(&alice.id, alice.account, 1, &sealed, &w),
        Received::Accepted(log)
    );
    w.groups.insert(id, g);
    let m = text(id, 2, "only me here");
    let sealed = seal(&alice.id, alice.account, 1, &[alice.pin()], &m, &rnd(2)).unwrap();
    assert_eq!(
        receive(&alice.id, alice.account, 1, &sealed, &w),
        Received::Accepted(m)
    );
    // Bob is not in it: what he seals to her as of that group is refused.
    let sealed = seal(
        &bob.id,
        bob.account,
        1,
        &[alice.pin()],
        &text(id, 3, "hi"),
        &rnd(3),
    )
    .unwrap();
    assert_eq!(
        receive(&alice.id, alice.account, 1, &sealed, &w),
        Received::Rejected(Reject::NotMember)
    );
}

/// A group's picture: its operation with its bytes, from a member only.
#[test]
fn a_picture_is_taken_from_a_member_of_the_group_and_waits_or_is_refused_from_anybody_else() {
    use chat_core::wire::{GroupPicture, PictureRef};
    let (alice, bob, mallory) = (who(1), who(2), who(66));
    let mut w = World::knowing(&[&alice, &bob, &mallory]);
    let g = group_of(&w, &alice, &[&bob]);
    let id = *g.id();
    let bytes = b"a picture".to_vec();
    let op = g.make_op(
        &alice.id,
        alice.account,
        1,
        5,
        What::Picture(PictureRef::of(&bytes, "image/webp")),
    );
    let m = msg(
        id,
        1,
        Body::Picture(GroupPicture {
            op: op.clone(),
            bytes: bytes.clone(),
        }),
    );
    // Bob has no log of the group yet: it waits for it (the caller holds what is of an unknown conversation).
    let sealed = seal(&alice.id, alice.account, 1, &[bob.pin()], &m, &rnd(1)).unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Rejected(Reject::UnknownConversation)
    );
    // With the group: taken from a member.
    w.groups.insert(id, g.clone());
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Accepted(m.clone())
    );
    // Not from somebody who is not in it, whatever operation she signs or forwards.
    let hers = g.make_op(
        &mallory.id,
        mallory.account,
        1,
        6,
        What::Picture(PictureRef::of(&bytes, "image/webp")),
    );
    for op in [hers, op.clone()] {
        let m = msg(
            id,
            2,
            Body::Picture(GroupPicture {
                op,
                bytes: bytes.clone(),
            }),
        );
        let sealed = seal(&mallory.id, mallory.account, 1, &[bob.pin()], &m, &rnd(2)).unwrap();
        assert_eq!(
            receive(&bob.id, bob.account, 1, &sealed, &w),
            Received::Rejected(Reject::NotMember)
        );
    }
    // An operation of another group than the message's conversation; and never in a conversation of two.
    let (other, _) = (group_of(&w, &alice, &[&bob]), ());
    let stray = Group::new([0x44; 16]).make_op(
        &alice.id,
        alice.account,
        1,
        7,
        What::Picture(PictureRef::of(&bytes, "image/webp")),
    );
    let m = msg(
        id,
        3,
        Body::Picture(GroupPicture {
            op: stray,
            bytes: bytes.clone(),
        }),
    );
    let sealed = seal(&alice.id, alice.account, 1, &[bob.pin()], &m, &rnd(3)).unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Rejected(Reject::BadOps)
    );
    let _ = other;
    let dm = conv::dm(alice.account, bob.account);
    let in_dm = Group::new(dm).make_op(
        &alice.id,
        alice.account,
        1,
        8,
        What::Picture(PictureRef::of(&bytes, "image/webp")),
    );
    let m = msg(dm, 4, Body::Picture(GroupPicture { op: in_dm, bytes }));
    let sealed = seal(&alice.id, alice.account, 1, &[bob.pin()], &m, &rnd(4)).unwrap();
    assert_eq!(
        receive(&bob.id, bob.account, 1, &sealed, &w),
        Received::Rejected(Reject::BadOps)
    );
}
