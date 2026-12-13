mod common;
use chat_core::conv;
use chat_core::group::{fold, op_hash, sign_op, Applied, Group, GroupError};
use chat_core::seal::{open, seal, OpenError};
use chat_core::wire::{
    self, Body, Create, GroupOps, GroupPicture, Members, Message, Name, PictureRef, SignedOp, What,
    MAX_PICTURE_BYTES,
};
use common::*;

const SALT: [u8; 16] = [0x5A; 16];

fn create(by: &Who, members: &[&Who], name: &str) -> (Group, SignedOp) {
    let group = Group::new(conv::group(by.account, &SALT));
    let what = What::Create(Create {
        name: name.into(),
        members: members.iter().map(|m| m.account).collect(),
        salt: SALT,
    });
    let op = group.make_op(&by.id, by.account, by.version, 1000, what);
    (group, op)
}
fn add(g: &Group, by: &Who, members: &[&Who]) -> SignedOp {
    let what = What::Add(Members {
        members: members.iter().map(|m| m.account).collect(),
    });
    g.make_op(&by.id, by.account, by.version, 2000, what)
}
fn remove(g: &Group, by: &Who, members: &[&Who]) -> SignedOp {
    let what = What::Remove(Members {
        members: members.iter().map(|m| m.account).collect(),
    });
    g.make_op(&by.id, by.account, by.version, 3000, what)
}
fn rename(g: &Group, by: &Who, name: &str, at_ms: u64) -> SignedOp {
    g.make_op(
        &by.id,
        by.account,
        by.version,
        at_ms,
        What::Rename(Name { name: name.into() }),
    )
}
fn leave(g: &Group, by: &Who) -> SignedOp {
    g.make_op(&by.id, by.account, by.version, 5000, What::Leave)
}

#[test]
fn create_add_remove_leave_rename_fold_to_the_expected_group() {
    let (alice, bob, carol, dave) = (who(1), who(2), who(3), who(4));
    let w = World::knowing(&[&alice, &bob, &carol, &dave]);
    let (mut g, op) = create(&alice, &[&bob], "friends");
    assert_eq!(g.head(), None);
    assert_eq!(
        g.apply(&op, w.key_of()),
        Ok(Applied::New {
            audience: vec![alice.account, bob.account]
        })
    );
    assert_eq!(
        (g.name(), g.admin(), g.members()),
        (
            "friends",
            Some(alice.account),
            &[alice.account, bob.account][..]
        )
    );

    // Any member adds.
    let op = add(&g, &bob, &[&carol, &dave]);
    assert_eq!(
        g.apply(&op, w.key_of()),
        Ok(Applied::New {
            audience: vec![alice.account, bob.account, carol.account, dave.account]
        })
    );
    // Any member renames.
    let op = rename(&g, &carol, "best friends", 1);
    assert!(g.apply(&op, w.key_of()).is_ok());
    assert_eq!(g.name(), "best friends");
    // The admin removes; the removed one is in the audience of that operation.
    let op = remove(&g, &alice, &[&dave]);
    assert_eq!(
        g.apply(&op, w.key_of()),
        Ok(Applied::New {
            audience: vec![alice.account, bob.account, carol.account, dave.account]
        })
    );
    assert!(!g.is_member(dave.account));
    // The admin leaves: the longest-standing member is the admin.
    let op = leave(&g, &alice);
    assert!(g.apply(&op, w.key_of()).is_ok());
    assert_eq!(g.admin(), Some(bob.account));
    assert_eq!(g.members(), &[bob.account, carol.account]);
    // A member leaves.
    let op = leave(&g, &carol);
    assert!(g.apply(&op, w.key_of()).is_ok());
    assert_eq!(g.members(), &[bob.account]);
    assert_eq!(g.head().unwrap().0, 5);
    assert_eq!(g.head().unwrap().1, op_hash(&g.log()[5]));

    // The same log folds to the same group anywhere, and again here as duplicates.
    let again = fold(g.log(), w.key_of()).unwrap();
    assert_eq!(again, g);
    let log = g.log().to_vec();
    for op in &log {
        assert_eq!(g.apply(op, w.key_of()), Ok(Applied::Duplicate));
    }
    assert_eq!(again, g);
}

#[test]
fn an_operation_out_of_sequence_or_with_another_prev_is_refused() {
    let (alice, bob, carol) = (who(1), who(2), who(3));
    let w = World::knowing(&[&alice, &bob, &carol]);
    let (mut g, c) = create(&alice, &[&bob], "g");
    g.apply(&c, w.key_of()).unwrap();
    let r1 = rename(&g, &bob, "one", 1);
    let mut ahead = g.clone();
    ahead.apply(&r1, w.key_of()).unwrap();
    let r2 = rename(&ahead, &bob, "two", 2);
    // seq 2 before seq 1.
    assert_eq!(g.apply(&r2, w.key_of()), Err(GroupError::Gap));
    // The right seq, signed, but after some other operation.
    let mut op = r1.op.clone();
    op.prev = [9; 32];
    let stray = sign_op(&bob.id, op, bob.account, 1);
    assert_eq!(g.apply(&stray, w.key_of()), Err(GroupError::PrevMismatch));
    // An operation of another group.
    let (other, _) = create(&bob, &[&alice], "other");
    let foreign = rename(&other, &bob, "x", 1);
    assert_eq!(g.apply(&foreign, w.key_of()), Err(GroupError::WrongGroup));
    // A second Create, and a first operation that is not one.
    let mut op = c.op.clone();
    op.seq = 1;
    op.prev = g.head().unwrap().1;
    assert_eq!(
        g.apply(&sign_op(&alice.id, op, alice.account, 1), w.key_of()),
        Err(GroupError::BadCreate)
    );
    let fresh = Group::new(*g.id());
    let first = rename(&fresh, &alice, "x", 1);
    assert_eq!(
        fresh.clone().apply(&first, w.key_of()),
        Err(GroupError::BadCreate)
    );
    assert_eq!(fold(&[], w.key_of()), Err(GroupError::Empty));
}

#[test]
fn a_group_id_is_derived_from_its_creator_so_it_cannot_be_a_1_to_1_conversation_or_another_creators(
) {
    let (alice, bob, mallory) = (who(1), who(2), who(66));
    let w = World::knowing(&[&alice, &bob, &mallory]);
    // Mallory wants a "group" whose id is the conversation of alice and bob.
    let target = conv::dm(alice.account, bob.account);
    let mut g = Group::new(target);
    let what = What::Create(Create {
        name: "x".into(),
        members: vec![bob.account],
        salt: SALT,
    });
    let op = g.make_op(&mallory.id, mallory.account, 1, 1, what.clone());
    assert_eq!(g.apply(&op, w.key_of()), Err(GroupError::BadCreate));
    // Or alice's group id, with herself as creator.
    let mut g = Group::new(conv::group(alice.account, &SALT));
    let op = g.make_op(&mallory.id, mallory.account, 1, 1, what);
    assert_eq!(g.apply(&op, w.key_of()), Err(GroupError::BadCreate));
}

#[test]
fn a_non_members_operation_is_refused() {
    let (alice, bob, carol, mallory) = (who(1), who(2), who(3), who(66));
    let w = World::knowing(&[&alice, &bob, &carol, &mallory]);
    let (mut g, c) = create(&alice, &[&bob], "g");
    g.apply(&c, w.key_of()).unwrap();
    let before = g.clone();
    assert_eq!(
        g.apply(&add(&g, &mallory, &[&mallory]), w.key_of()),
        Err(GroupError::NotMember)
    );
    assert_eq!(
        g.apply(&rename(&g, &mallory, "mine", 1), w.key_of()),
        Err(GroupError::NotMember)
    );
    assert_eq!(
        g.apply(&leave(&g, &mallory), w.key_of()),
        Err(GroupError::NotMember)
    );
    assert_eq!(g, before);
    // One who left is not a member any more.
    g.apply(&leave(&g, &bob), w.key_of()).unwrap();
    assert_eq!(
        g.apply(&add(&g, &bob, &[&carol]), w.key_of()),
        Err(GroupError::NotMember)
    );
}

#[test]
fn a_remove_by_a_member_who_is_not_the_admin_is_refused() {
    let (alice, bob, carol) = (who(1), who(2), who(3));
    let w = World::knowing(&[&alice, &bob, &carol]);
    let (mut g, c) = create(&alice, &[&bob, &carol], "g");
    g.apply(&c, w.key_of()).unwrap();
    assert_eq!(
        g.apply(&remove(&g, &bob, &[&carol]), w.key_of()),
        Err(GroupError::NotAdmin)
    );
    assert_eq!(
        g.apply(&remove(&g, &bob, &[&alice]), w.key_of()),
        Err(GroupError::NotAdmin)
    );
    assert_eq!(g.members().len(), 3);
    // The admin: not itself (that is Leave), not a stranger, not nobody.
    assert_eq!(
        g.apply(&remove(&g, &alice, &[&alice]), w.key_of()),
        Err(GroupError::Invalid)
    );
    assert_eq!(
        g.apply(&remove(&g, &alice, &[&who(9)]), w.key_of()),
        Err(GroupError::Invalid)
    );
    assert_eq!(
        g.apply(&remove(&g, &alice, &[]), w.key_of()),
        Err(GroupError::Invalid)
    );
    assert!(g.apply(&remove(&g, &alice, &[&carol]), w.key_of()).is_ok());
}

#[test]
fn the_cap_is_32_members_a_33rd_is_refused() {
    let people: Vec<Who> = (1..=34).map(who).collect();
    let refs: Vec<&Who> = people.iter().collect();
    let w = World::knowing(&refs);
    // A Create of 33 is not even an encodable operation (the wire bounds
    // the list at 31 others), so nobody can sign or receive one.
    let (mut g, c) = create(&people[0], &refs[1..33], "too many");
    assert!(chat_core::wire::pack(&c).is_err());
    assert_eq!(g.apply(&c, w.key_of()), Err(GroupError::Invalid));
    assert_eq!(g.members().len(), 0);
    // A Create of 32 stands.
    let (mut g, c) = create(&people[0], &refs[1..32], "full");
    g.apply(&c, w.key_of()).unwrap();
    assert_eq!(g.members().len(), 32);
    assert_eq!(
        g.apply(&add(&g, &people[1], &[&people[32]]), w.key_of()),
        Err(GroupError::Full)
    );
    // After one leaves there is room for one, not two.
    g.apply(&leave(&g, &people[5]), w.key_of()).unwrap();
    assert_eq!(
        g.apply(
            &add(&g, &people[1], &[&people[32], &people[33]]),
            w.key_of()
        ),
        Err(GroupError::Full)
    );
    assert!(g
        .apply(&add(&g, &people[1], &[&people[32]]), w.key_of())
        .is_ok());
    assert_eq!(g.members().len(), 32);
    // Adding one who is a member, or the same one twice.
    g.apply(&leave(&g, &people[6]), w.key_of()).unwrap();
    assert_eq!(
        g.apply(&add(&g, &people[1], &[&people[2]]), w.key_of()),
        Err(GroupError::Invalid)
    );
    g.apply(&leave(&g, &people[7]), w.key_of()).unwrap();
    assert_eq!(
        g.apply(
            &add(&g, &people[1], &[&people[33], &people[33]]),
            w.key_of()
        ),
        Err(GroupError::Invalid)
    );
}

#[test]
fn an_operation_signed_with_a_wrong_key_or_altered_after_signing_is_refused() {
    let (alice, bob, carol, mallory) = (who(1), who(2), who(3), who(66));
    let w = World::knowing(&[&alice, &bob, &carol, &mallory]);
    let (mut g, c) = create(&alice, &[&bob], "g");
    // A Create "by alice" that mallory signed.
    let forged = sign_op(&mallory.id, c.op.clone(), alice.account, 1);
    assert_eq!(g.apply(&forged, w.key_of()), Err(GroupError::BadSignature));
    g.apply(&c, w.key_of()).unwrap();
    // "bob adds mallory", signed by mallory.
    let real = add(&g, &bob, &[&mallory]);
    let forged = sign_op(&mallory.id, real.op.clone(), bob.account, 1);
    assert_eq!(g.apply(&forged, w.key_of()), Err(GroupError::BadSignature));
    // Bob's operation with its content changed.
    let mut altered = add(&g, &bob, &[&carol]);
    altered.op.what = What::Add(Members {
        members: vec![mallory.account],
    });
    assert_eq!(g.apply(&altered, w.key_of()), Err(GroupError::BadSignature));
    // Bob's operation relabelled as alice's (to make a Remove the admin's).
    let mut relabelled = add(&g, &bob, &[&carol]);
    relabelled.by = alice.account;
    assert_eq!(
        g.apply(&relabelled, w.key_of()),
        Err(GroupError::BadSignature)
    );
    // A key version the receiver has no pin for.
    let unknown = g.make_op(&bob.id, bob.account, 7, 1, What::Leave);
    assert_eq!(g.apply(&unknown, w.key_of()), Err(GroupError::UnknownKey));
    assert_eq!(g.members(), &[alice.account, bob.account]);
}

#[test]
fn two_operations_for_one_seq_the_same_one_stands_on_both_sides_whatever_the_order() {
    let (alice, bob, carol) = (who(1), who(2), who(3));
    let w = World::knowing(&[&alice, &bob, &carol]);
    let (mut base, c) = create(&alice, &[&bob, &carol], "g");
    base.apply(&c, w.key_of()).unwrap();
    let mut bob_wins = 0;
    for round in 0..12u64 {
        // Bob and carol each rename at seq 1 without having seen the other;
        // bob goes on to a second operation on top of his own.
        let b1 = rename(&base, &bob, "bob's name", round);
        let c1 = rename(&base, &carol, "carol's name", round);
        let mut bobs = base.clone();
        bobs.apply(&b1, w.key_of()).unwrap();
        let b2 = rename(&bobs, &bob, "bob's second", round);

        // Side one: bob's two, then carol's.
        let mut one = base.clone();
        one.apply(&b1, w.key_of()).unwrap();
        one.apply(&b2, w.key_of()).unwrap();
        let r1 = one.apply(&c1, w.key_of());
        // Side two: carol's, then bob's two.
        let mut two = base.clone();
        two.apply(&c1, w.key_of()).unwrap();
        let r2 = two.apply(&b1, w.key_of());
        let r3 = two.apply(&b2, w.key_of());

        assert_eq!(one, two, "round {round}");
        if op_hash(&b1) < op_hash(&c1) {
            bob_wins += 1;
            assert_eq!(r1, Err(GroupError::LostFork));
            assert!(
                matches!(r2, Ok(Applied::Replaced { ref dropped, .. }) if dropped == &vec![c1.clone()])
            );
            assert!(matches!(r3, Ok(Applied::New { .. })));
            assert_eq!(one.name(), "bob's second");
        } else {
            assert!(
                matches!(r1, Ok(Applied::Replaced { ref dropped, .. }) if dropped == &vec![b1.clone(), b2.clone()])
            );
            assert_eq!(r2, Err(GroupError::LostFork));
            assert_eq!(r3, Err(GroupError::PrevMismatch));
            assert_eq!(one.name(), "carol's name");
            // Bob issues his second again on the log that stands.
            let again = rename(&one, &bob, "bob's second", round);
            one.apply(&again, w.key_of()).unwrap();
            two.apply(&again, w.key_of()).unwrap();
            assert_eq!(one, two);
        }
    }
    assert!(
        bob_wins > 0 && bob_wins < 12,
        "both outcomes were exercised: {bob_wins}"
    );
}

#[test]
fn at_one_seq_the_admins_operation_stands_over_a_members_whatever_the_hashes() {
    let (alice, bob, carol) = (who(1), who(2), who(3));
    let w = World::knowing(&[&alice, &bob, &carol]);
    let (mut base, c) = create(&alice, &[&bob, &carol], "g");
    base.apply(&c, w.key_of()).unwrap();
    let removal = remove(&base, &alice, &[&carol]);
    for round in 0..12u64 {
        // Carol, about to be removed, issues something for the same seq.
        let hers = rename(&base, &carol, "still here", round);
        let mut one = base.clone();
        one.apply(&removal, w.key_of()).unwrap();
        assert_eq!(one.apply(&hers, w.key_of()), Err(GroupError::LostFork));
        let mut two = base.clone();
        two.apply(&hers, w.key_of()).unwrap();
        assert!(matches!(
            two.apply(&removal, w.key_of()),
            Ok(Applied::Replaced { .. })
        ));
        assert_eq!(one, two);
        assert!(!one.is_member(carol.account));
    }
}

#[test]
fn a_removed_member_has_no_slot_in_later_messages_and_cannot_open_them() {
    let (alice, bob, carol) = (who(1), who(2), who(3));
    let w = World::knowing(&[&alice, &bob, &carol]);
    let (mut g, c) = create(&alice, &[&bob, &carol], "g");
    g.apply(&c, w.key_of()).unwrap();
    let pins = |g: &Group| g.members().iter().map(|a| w.pins[a]).collect::<Vec<_>>();

    let before = seal(
        &alice.id,
        alice.account,
        1,
        &pins(&g),
        &text(*g.id(), 1, "all three"),
        &rnd(1),
    )
    .unwrap();
    assert!(open(&carol.id, carol.account, 1, &before, &alice.pin()).is_ok());

    g.apply(&remove(&g, &alice, &[&carol]), w.key_of()).unwrap();
    let after = seal(
        &alice.id,
        alice.account,
        1,
        &pins(&g),
        &text(*g.id(), 2, "without carol"),
        &rnd(2),
    )
    .unwrap();
    assert!(after.slots.iter().all(|s| s.to != carol.account));
    assert_eq!(
        open(&carol.id, carol.account, 1, &after, &alice.pin()),
        Err(OpenError::NotForMe)
    );
    assert!(open(&bob.id, bob.account, 1, &after, &alice.pin()).is_ok());
    // Carol cannot use the slot of the earlier message on the later one:
    // the envelope is signed, and the content key is another.
    let mut spliced = after.clone();
    spliced.slots.push(before.slots[2].clone());
    assert_eq!(
        open(&carol.id, carol.account, 1, &spliced, &alice.pin()),
        Err(OpenError::BadSignature)
    );
}

/// A GROUP OF ONE: a Create that names nobody else is a group whose only
/// member, and admin, is its creator. It holds messages (sealed to the
/// creator's own key alone), and people are added to it later.
#[test]
fn a_group_is_created_by_its_creator_alone_holds_messages_and_grows_later() {
    let (alice, bob, carol) = (who(1), who(2), who(3));
    let w = World::knowing(&[&alice, &bob, &carol]);
    let (mut g, op) = create(&alice, &[], "just me");
    assert_eq!(
        g.apply(&op, w.key_of()),
        Ok(Applied::New {
            audience: vec![alice.account]
        })
    );
    assert_eq!(
        (g.name(), g.admin(), g.members()),
        ("just me", Some(alice.account), &[alice.account][..])
    );
    assert_eq!(fold(g.log(), w.key_of()).unwrap(), g);
    let pins = |g: &Group| g.members().iter().map(|a| w.pins[a]).collect::<Vec<_>>();

    // A message in it has one slot, the creator's own: another device of hers opens it, nobody else does.
    let alone = text(*g.id(), 1, "a list for later");
    let sealed = seal(&alice.id, alice.account, 1, &pins(&g), &alone, &rnd(1)).unwrap();
    assert_eq!(
        sealed.slots.iter().map(|s| s.to).collect::<Vec<_>>(),
        [alice.account]
    );
    assert_eq!(
        open(&alice.id, alice.account, 1, &sealed, &alice.pin()),
        Ok(alone)
    );
    assert_eq!(
        open(&bob.id, bob.account, 1, &sealed, &alice.pin()),
        Err(OpenError::NotForMe)
    );

    // Nobody but the member writes its log; she adds people later, and what follows is sealed to them too.
    assert_eq!(
        g.clone().apply(&add(&g, &bob, &[&bob]), w.key_of()),
        Err(GroupError::NotMember)
    );
    let op = add(&g, &alice, &[&bob, &carol]);
    assert_eq!(
        g.apply(&op, w.key_of()),
        Ok(Applied::New {
            audience: vec![alice.account, bob.account, carol.account]
        })
    );
    assert_eq!(g.members(), [alice.account, bob.account, carol.account]);
    let later = text(*g.id(), 2, "welcome");
    let sealed2 = seal(&alice.id, alice.account, 1, &pins(&g), &later, &rnd(2)).unwrap();
    assert_eq!(
        open(&bob.id, bob.account, 1, &sealed2, &alice.pin()),
        Ok(later)
    );
    // What was said before they joined stays closed to them.
    assert_eq!(
        open(&bob.id, bob.account, 1, &sealed, &alice.pin()),
        Err(OpenError::NotForMe)
    );
    // The whole log, as a new member is sent it, folds to the same group.
    assert_eq!(fold(g.log(), w.key_of()).unwrap(), g);

    // The last member leaving leaves a group of nobody, with no admin.
    let (mut solo, op) = create(&alice, &[], "empty");
    solo.apply(&op, w.key_of()).unwrap();
    solo.apply(&leave(&solo, &alice), w.key_of()).unwrap();
    assert_eq!((solo.members().len(), solo.admin()), (0, None));
}

// ------------------------------------------------------------ the picture

fn picture(g: &Group, by: &Who, bytes: &[u8], at_ms: u64) -> SignedOp {
    g.make_op(
        &by.id,
        by.account,
        by.version,
        at_ms,
        What::Picture(PictureRef::of(bytes, "image/webp")),
    )
}

#[test]
fn any_member_sets_the_picture_the_fold_gives_the_last_one_and_it_can_be_taken_away() {
    let (alice, bob, carol) = (who(1), who(2), who(3));
    let w = World::knowing(&[&alice, &bob, &carol]);
    let (mut g, c) = create(&alice, &[&bob], "g");
    g.apply(&c, w.key_of()).unwrap();
    assert_eq!(g.picture(), None);
    // A member who is not the admin sets it; the audience is the members.
    let first = picture(&g, &bob, b"first picture", 10);
    assert_eq!(
        g.apply(&first, w.key_of()),
        Ok(Applied::New {
            audience: vec![alice.account, bob.account]
        })
    );
    assert_eq!(
        g.picture(),
        Some(&PictureRef::of(b"first picture", "image/webp"))
    );
    assert_eq!(g.picture_op().map(|op| op.by), Some(bob.account));
    // Something else in between leaves it.
    let op = rename(&g, &alice, "named", 11);
    g.apply(&op, w.key_of()).unwrap();
    assert_eq!(
        g.picture().map(|p| p.hash),
        Some(PictureRef::of(b"first picture", "image/webp").hash)
    );
    // The admin changes it: the last one stands.
    let second = picture(&g, &alice, b"second picture", 12);
    g.apply(&second, w.key_of()).unwrap();
    assert_eq!(
        g.picture(),
        Some(&PictureRef::of(b"second picture", "image/webp"))
    );
    assert_eq!(g.picture_op().map(|op| op.by), Some(alice.account));
    // The bytes an operation names are known by their hash and size; others are not.
    assert!(g.names_picture(b"first picture") && g.names_picture(b"second picture"));
    assert!(!g.names_picture(b"second pictur3") && !g.names_picture(b""));
    assert!(
        g.picture().unwrap().names(b"second picture")
            && !g.picture().unwrap().names(b"first picture")
    );
    // The same log folds to the same picture anywhere.
    assert_eq!(fold(g.log(), w.key_of()).unwrap().picture(), g.picture());
    // Taken away.
    let op = g.make_op(
        &bob.id,
        bob.account,
        1,
        13,
        What::Picture(PictureRef::none()),
    );
    g.apply(&op, w.key_of()).unwrap();
    assert_eq!((g.picture(), g.picture_op()), (None, None));
    assert_eq!(fold(g.log(), w.key_of()).unwrap().picture(), None);
}

#[test]
fn a_non_member_cannot_set_the_picture_and_one_over_its_bounds_is_refused() {
    let (alice, bob, carol) = (who(1), who(2), who(3));
    let w = World::knowing(&[&alice, &bob, &carol]);
    let (mut g, c) = create(&alice, &[&bob], "g");
    g.apply(&c, w.key_of()).unwrap();
    assert_eq!(
        g.apply(&picture(&g, &carol, b"mine", 5), w.key_of()),
        Err(GroupError::NotMember)
    );
    // A removed member cannot either.
    let op = remove(&g, &alice, &[&bob]);
    g.apply(&op, w.key_of()).unwrap();
    assert_eq!(
        g.apply(&picture(&g, &bob, b"still mine", 6), w.key_of()),
        Err(GroupError::NotMember)
    );
    assert_eq!(g.picture(), None);
    // Over the bound, of no kind a picture may be, or half "none".
    let refused = |what: PictureRef| {
        g.clone().apply(
            &g.make_op(&alice.id, alice.account, 1, 7, What::Picture(what)),
            w.key_of(),
        )
    };
    let good = PictureRef {
        hash: [7; 32],
        mime: "image/jpeg".into(),
        size: MAX_PICTURE_BYTES as u32,
    };
    assert!(refused(good.clone()).is_ok());
    assert_eq!(
        refused(PictureRef {
            size: MAX_PICTURE_BYTES as u32 + 1,
            ..good.clone()
        }),
        Err(GroupError::Invalid)
    );
    assert_eq!(
        refused(PictureRef {
            mime: "text/html".into(),
            ..good.clone()
        }),
        Err(GroupError::Invalid)
    );
    assert_eq!(
        refused(PictureRef {
            mime: "image/svg+xml".into(),
            ..good.clone()
        }),
        Err(GroupError::Invalid)
    );
    assert_eq!(
        refused(PictureRef {
            size: 0,
            ..good.clone()
        }),
        Err(GroupError::Invalid)
    );
    assert!(refused(PictureRef::none()).is_ok());
    // A signed operation whose picture was altered after signing does not verify.
    let mut altered = picture(&g, &alice, b"a", 8);
    if let What::Picture(p) = &mut altered.op.what {
        p.hash[0] ^= 1;
    }
    assert_eq!(g.apply(&altered, w.key_of()), Err(GroupError::BadSignature));
}

#[test]
fn two_pictures_for_one_seq_converge_on_the_same_one_whatever_the_order() {
    let (alice, bob, carol) = (who(1), who(2), who(3));
    let w = World::knowing(&[&alice, &bob, &carol]);
    let (mut g, c) = create(&alice, &[&bob, &carol], "g");
    g.apply(&c, w.key_of()).unwrap();
    // Two members who are not the admin set a picture at once.
    let (b, k) = (
        picture(&g, &bob, b"bob's", 20),
        picture(&g, &carol, b"carol's", 20),
    );
    let (mut one, mut two) = (g.clone(), g.clone());
    let _ = one.apply(&b, w.key_of());
    let _ = one.apply(&k, w.key_of());
    let _ = two.apply(&k, w.key_of());
    let _ = two.apply(&b, w.key_of());
    assert_eq!(one, two);
    let winner = if op_hash(&b) < op_hash(&k) {
        &b"bob's"[..]
    } else {
        &b"carol's"[..]
    };
    assert!(one.picture().unwrap().names(winner));
    assert_eq!(one.log().len(), 2);
    // The admin's stands over a member's.
    let a = picture(&g, &alice, b"alice's", 20);
    for device in [&mut one, &mut two] {
        assert!(matches!(
            device.apply(&a, w.key_of()),
            Ok(Applied::Replaced { .. })
        ));
    }
    assert_eq!(one, two);
    assert!(one.picture().unwrap().names(b"alice's"));
}

#[test]
fn what_was_packed_before_pictures_existed_packs_the_same_and_a_picture_fits_the_mailbox() {
    let (alice, bob) = (who(1), who(2));
    let w = World::knowing(&[&alice, &bob]);
    let (mut g, c) = create(&alice, &[&bob], "g");
    g.apply(&c, w.key_of()).unwrap();
    // `What` grew at its end: the alternatives before it keep their numbers (the first byte of a packed `What`).
    let index = |what: &What| psio::to_pssz(what)[0];
    assert_eq!(index(&c.op.what), 0);
    assert_eq!(index(&What::Add(Members::default())), 1);
    assert_eq!(index(&What::Remove(Members::default())), 2);
    assert_eq!(index(&What::Leave), 3);
    assert_eq!(index(&What::Rename(Name::default())), 4);
    assert_eq!(index(&What::Picture(PictureRef::none())), 5);
    // `GroupOps` is what it was: its operations and nothing else, in the same bytes.
    #[derive(psio::PsszPack, psio::PsszUnpack)]
    struct GroupOpsBefore {
        #[psio(max = 128)]
        ops: Vec<SignedOp>,
    }
    let before = psio::to_pssz(&GroupOpsBefore {
        ops: g.log().to_vec(),
    });
    assert_eq!(
        psio::from_pssz::<GroupOps>(&before).unwrap(),
        GroupOps {
            ops: g.log().to_vec()
        }
    );
    assert_eq!(
        psio::to_pssz(&GroupOps {
            ops: g.log().to_vec()
        }),
        before
    );
    // And `Body`'s alternatives before the new one keep theirs: a group message packs with selector 3.
    assert_eq!(psio::to_pssz(&Body::Group(GroupOps { ops: vec![] }))[0], 3);

    // A picture of the most bytes, with its operation, sealed to a full group, is within the mailbox.
    let bytes = vec![0xA5u8; MAX_PICTURE_BYTES];
    let op = g.make_op(
        &alice.id,
        alice.account,
        1,
        9,
        What::Picture(PictureRef::of(&bytes, "image/webp")),
    );
    let message = Message {
        id: [1; 16],
        conv: *g.id(),
        sent_ms: 9,
        body: Body::Picture(GroupPicture {
            op: op.clone(),
            bytes: bytes.clone(),
        }),
    };
    let everyone: Vec<Who> = (1..=32).map(who).collect();
    let pins: Vec<_> = everyone.iter().map(|w| w.pin()).collect();
    let sealed = seal(&alice.id, alice.account, 1, &pins, &message, &rnd(3)).unwrap();
    let packed = wire::pack(&sealed).unwrap();
    assert!(packed.len() <= wire::MAX_MAILBOX, "{} bytes", packed.len());
    assert!(packed.len() > MAX_PICTURE_BYTES + 32 * 60);
    // One byte more than the bound does not pack.
    let over = Message {
        body: Body::Picture(GroupPicture {
            op,
            bytes: vec![0; MAX_PICTURE_BYTES + 1],
        }),
        ..message
    };
    assert!(wire::pack(&over).is_err());
}
