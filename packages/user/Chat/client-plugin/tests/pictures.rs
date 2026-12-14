//! A group's picture: named by a signed operation of the group's log, its
//! bytes sealed to the members beside it. Three devices.

mod common;
use chat_client_plugin::api::{OutPicture, Picture, MAX_PICTURE_BYTES};
use chat_core::group::Group;
use chat_core::keys::digest;
use chat_core::wire::{self, Body, GroupPicture, Message, PictureRef, Sealed, What};
use chat_core::{seal, Identity};
use common::*;

/// Three accounts that have each opened a conversation with the others (nobody is a stranger).
fn three() -> (World, Peer, Peer, Peer) {
    let world = World::new();
    let (alice, bob, carol) = (
        world.member("alice"),
        world.member("bob"),
        world.member("carol"),
    );
    for (peer, others) in [
        (&alice, ["bob", "carol"]),
        (&bob, ["alice", "carol"]),
        (&carol, ["alice", "bob"]),
    ] {
        for other in others {
            peer.open_dm(other);
        }
    }
    (world, alice, bob, carol)
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

/// Bytes that stand for a small picture (the plugin never decodes one: it is the view's to draw).
fn pixels(seed: u8, len: usize) -> Vec<u8> {
    (0..len)
        .map(|at| seed.wrapping_add(at as u8).wrapping_mul(31))
        .collect()
}

fn hash_of(bytes: &[u8]) -> String {
    hex(&digest(b"", bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn group(peer: &Peer, name: &str, with: &[&str], picture: Option<&[u8]>) -> String {
    peer.call(
        "create_group",
        (
            name.to_string(),
            names(with),
            picture.map(|bytes| OutPicture {
                mime: "image/webp".to_string(),
                bytes: bytes.to_vec(),
            }),
        ),
    )
}

fn set(peer: &Peer, conv: &str, bytes: &[u8]) -> Result<(), String> {
    peer.try_done(
        "set_group_picture",
        (conv.to_string(), bytes.to_vec(), "image/webp".to_string()),
    )
}

/// What a device shows as the group's picture: the hash its list and its sheet say (the same), and the bytes.
fn shown(peer: &Peer, conv: &str) -> Option<(String, Vec<u8>)> {
    let (line, info) = (peer.conv(conv).unwrap().picture, peer.info(conv).picture);
    assert_eq!(line, info, "{}: the list and the sheet", peer.user);
    let got = peer.try_call::<_, Picture>("group_picture", (conv.to_string(),));
    match line {
        Some(hash) => {
            let got = got.unwrap_or_else(|error| panic!("{}: {error}", peer.user));
            assert_eq!(
                (got.hash.as_str(), got.mime.as_str()),
                (hash.as_str(), "image/webp")
            );
            assert_eq!(
                hash_of(&got.bytes),
                hash,
                "{}: the bytes are what the hash says",
                peer.user
            );
            Some((hash, got.bytes))
        }
        None => {
            assert!(
                got.is_err(),
                "{}: bytes of a picture the list does not show",
                peer.user
            );
            None
        }
    }
}

/// The lines that say the picture changed: (who, the new one's hash; empty: taken away).
fn changes(peer: &Peer, conv: &str) -> Vec<(String, String)> {
    peer.lines(conv)
        .into_iter()
        .filter(|line| line.kind == "group" && line.note == "picture")
        .map(|line| (line.from, line.text))
        .collect()
}

fn identity(user: &str) -> Identity {
    Identity::from_seed(
        &<[u8; 32]>::try_from(seed(user)).unwrap(),
        &[0xc0, 0xff, 0xee],
    )
}

fn id_of(conv: &str) -> [u8; 16] {
    let bytes: Vec<u8> = (0..16)
        .map(|at| u8::from_str_radix(&conv[2 * at..2 * at + 2], 16).unwrap())
        .collect();
    bytes.try_into().unwrap()
}

#[test]
fn a_picture_set_when_the_group_is_made_is_the_same_on_every_members_device() {
    let (world, alice, bob, carol) = three();
    let all = [&alice, &bob, &carol];
    let first = pixels(1, 3000);
    let before = alice.transactions();
    let conv = group(&alice, "Hiking", &["bob"], Some(&first));
    assert_eq!(
        alice.transactions() - before,
        1,
        "the group and its picture: one transaction"
    );
    assert_eq!(
        alice.applied().last().unwrap(),
        &["send", "send"],
        "the log to the new member, then the picture"
    );
    // (What the chain was given is sealed: the picture's bytes are nowhere in it.)
    assert!(world.chain(|chain| chain
        .mails
        .values()
        .all(|mail| !mail.body.windows(64).any(|part| part == &first[..64]))));
    world.settle(&all);
    for peer in [&alice, &bob] {
        assert_eq!(
            shown(peer, &conv),
            Some((hash_of(&first), first.clone())),
            "{}",
            peer.user
        );
        assert_eq!(
            changes(peer, &conv),
            [("alice".to_string(), hash_of(&first))],
            "{}",
            peer.user
        );
    }
    assert!(carol.conv(&conv).is_none());
    assert!(
        world.chain(|chain| chain.mails.is_empty() && chain.refused.is_empty()),
        "{:?}",
        world.chain(|chain| chain.refused.clone())
    );

    // It is there after a restart.
    let bob = world.restart(bob);
    assert_eq!(shown(&bob, &conv), Some((hash_of(&first), first.clone())));

    // A group of its maker alone: kept here, no transaction.
    let before = alice.transactions();
    let solo = group(&alice, "Shopping", &[], Some(&first));
    assert_eq!(alice.transactions(), before);
    assert_eq!(shown(&alice, &solo), Some((hash_of(&first), first.clone())));
    // And one made without: none, and nothing to give.
    let plain = group(&alice, "Plain", &["bob"], None);
    assert_eq!(shown(&alice, &plain), None);
    assert!(changes(&alice, &plain).is_empty());
}

#[test]
fn any_member_changes_it_later_everybody_sees_who_and_it_can_be_taken_away() {
    let (world, alice, bob, carol) = three();
    let all = [&alice, &bob, &carol];
    let conv = group(&alice, "Board", &["bob", "carol"], None);
    world.settle(&all);
    assert_eq!(shown(&bob, &conv), None);

    // Bob is a member and not the admin.
    let (first, second) = (pixels(2, MAX_PICTURE_BYTES), pixels(3, 500));
    let before = bob.transactions();
    set(&bob, &conv, &first).unwrap();
    assert_eq!(
        bob.transactions() - before,
        1,
        "a picture of the most bytes, to the members: one transaction"
    );
    assert_eq!(bob.applied().last().unwrap(), &["send"]);
    world.settle(&all);
    for peer in all {
        assert_eq!(
            shown(peer, &conv),
            Some((hash_of(&first), first.clone())),
            "{}",
            peer.user
        );
        assert_eq!(
            changes(peer, &conv),
            [("bob".to_string(), hash_of(&first))],
            "{}",
            peer.user
        );
    }
    // The same one again is nothing.
    let before = bob.transactions();
    set(&bob, &conv, &first).unwrap();
    assert_eq!(bob.transactions(), before);
    // Carol changes it.
    set(&carol, &conv, &second).unwrap();
    world.settle(&all);
    for peer in all {
        assert_eq!(
            shown(peer, &conv).unwrap().0,
            hash_of(&second),
            "{}",
            peer.user
        );
        assert_eq!(
            changes(peer, &conv).last().unwrap(),
            &("carol".to_string(), hash_of(&second)),
            "{}",
            peer.user
        );
    }
    // Alice takes it away: the generated one again, on every device.
    alice.done("remove_group_picture", (conv.clone(),));
    world.settle(&all);
    for peer in all {
        assert_eq!(shown(peer, &conv), None, "{}", peer.user);
        assert_eq!(
            changes(peer, &conv).last().unwrap(),
            &("alice".to_string(), String::new()),
            "{}",
            peer.user
        );
        assert_eq!(changes(peer, &conv).len(), 3);
    }
    let before = alice.transactions();
    alice.done("remove_group_picture", (conv.clone(),));
    assert_eq!(alice.transactions(), before, "none to take away: nothing");

    // What a view may not give.
    assert!(set(&alice, &conv, &pixels(4, MAX_PICTURE_BYTES + 1))
        .unwrap_err()
        .contains("8192"));
    assert!(set(&alice, &conv, &[]).is_err());
    assert!(alice
        .try_done(
            "set_group_picture",
            (conv.clone(), pixels(4, 10), "image/svg+xml".to_string())
        )
        .unwrap_err()
        .contains("image/webp"));
    assert!(alice
        .try_call::<_, String>(
            "create_group",
            (
                "Big".to_string(),
                names(&["bob"]),
                Some(OutPicture {
                    mime: "image/webp".into(),
                    bytes: pixels(4, MAX_PICTURE_BYTES + 1)
                })
            )
        )
        .is_err());
    assert!(
        alice.convs().iter().all(|line| line.title != "Big"),
        "refused before the group was made"
    );
    // Not in a conversation of two.
    let dm = alice.open_dm("bob");
    assert!(set(&alice, &dm, &second)
        .unwrap_err()
        .contains("not a group"));
    assert!(world.chain(|chain| chain.refused.is_empty()));
}

#[test]
fn a_member_added_later_gets_the_current_picture_with_the_log() {
    let (world, alice, bob, carol) = three();
    let all = [&alice, &bob, &carol];
    let (old, current) = (pixels(5, 1000), pixels(6, 2000));
    let conv = group(&alice, "Hiking", &["bob"], Some(&old));
    world.settle(&all);
    set(&bob, &conv, &current).unwrap();
    world.settle(&all);
    // Bob, who did not make the group, adds carol: the log, then the picture, in one transaction.
    let before = bob.transactions();
    bob.done("add_members", (conv.clone(), names(&["carol"])));
    assert_eq!(bob.transactions() - before, 1);
    assert_eq!(
        bob.applied().last().unwrap(),
        &["send", "send", "send"],
        "the operation to the members, the log to the new one, the picture to the new one"
    );
    world.settle(&all);
    assert_eq!(
        shown(&carol, &conv),
        Some((hash_of(&current), current.clone()))
    );
    // Carol's log says who set which, as everybody's does.
    assert_eq!(
        changes(&carol, &conv),
        [
            ("alice".to_string(), hash_of(&old)),
            ("bob".to_string(), hash_of(&current))
        ]
    );
    assert_eq!(changes(&carol, &conv), changes(&alice, &conv));

    // The picture arrives BEFORE the log (a slow node): it is held, and shown when the log is there.
    let other = group(&alice, "Later", &[], Some(&old));
    alice.done("add_members", (other.clone(), names(&["bob"])));
    bob.on(|host| {
        host.delay_mails = 1;
        assert!(host.pump());
    });
    world.settle(&all);
    assert_eq!(shown(&bob, &other), Some((hash_of(&old), old.clone())));
    let carol = world.restart(carol);
    assert_eq!(shown(&carol, &conv).unwrap().0, hash_of(&current));
}

#[test]
fn bytes_that_are_not_what_the_signed_operation_names_are_refused() {
    let (world, alice, bob, carol) = three();
    let all = [&alice, &bob, &carol];
    let conv = group(&alice, "Board", &["bob"], None);
    world.settle(&all);
    let real = pixels(7, 4000);
    // Bob sets a picture. The mail to alice is taken off the chain before her device sees it ...
    let at = world.chain(|chain| (chain.events.len(), chain.last + 1));
    set(&bob, &conv, &real).unwrap();
    let (_, honest) = world.chain(|chain| {
        (
            chain.events.remove(at.0),
            chain.mails.remove(&at.1).unwrap(),
        )
    });
    // ... and what she is sent instead is bob's signed operation with OTHER BYTES beside it, sealed and signed
    // as bob (a member's device that lies: nobody else could seal as him).
    let (me, him) = (account("alice"), account("bob"));
    let (mine, his) = (identity("alice"), identity("bob"));
    let Ok((chat_core::schema::ChatWire::Mail(sealed), None)) =
        chat_core::schema::open(chat_core::schema::Carrier::Mailbox, &honest.body)
    else {
        panic!("mail travels in its envelope")
    };
    let message = seal::open(&mine, me, 1, &sealed, &his.pinned(him, 1)).unwrap();
    let Body::Picture(GroupPicture { op, bytes }) = message.body.clone() else {
        panic!("a picture travels as Body::Picture")
    };
    assert_eq!(bytes, real);
    let lie = |id: u8, bytes: Vec<u8>| {
        let forged = Message {
            id: [id; 16],
            body: Body::Picture(GroupPicture {
                op: op.clone(),
                bytes,
            }),
            ..message.clone()
        };
        chat_core::schema::pack(&chat_core::schema::ChatWire::Mail(
            seal::seal(&his, him, 1, &[mine.pinned(me, 1)], &forged, &[id; 64]).unwrap(),
        ))
        .unwrap()
    };
    let mut other = real.clone();
    other[100] ^= 1;
    for (id, bytes) in [(1, other), (2, real[..3999].to_vec()), (3, Vec::new())] {
        let body = lie(id, bytes);
        world.chain(|chain| chain.send(him, vec![me], body).unwrap());
    }
    world.settle(&all);
    // The operation is bob's and stands (the log says he changed it); no bytes were taken, so no picture is shown.
    assert_eq!(
        changes(&alice, &conv),
        [("bob".to_string(), hash_of(&real))]
    );
    assert_eq!(shown(&alice, &conv), None);
    assert_eq!(shown(&bob, &conv).unwrap().0, hash_of(&real));
    // The honest mail arrives after all: the bytes are what the operation names, and are shown.
    world.chain(|chain| chain.send(him, vec![me], honest.body.clone()).unwrap());
    world.settle(&all);
    assert_eq!(shown(&alice, &conv), Some((hash_of(&real), real.clone())));
    assert_eq!(changes(&alice, &conv).len(), 1);
    assert!(
        world.chain(|chain| chain.mails.is_empty()),
        "every one of them was acknowledged"
    );
}

#[test]
fn somebody_who_is_not_a_member_cannot_change_it() {
    let (world, alice, bob, carol) = three();
    let all = [&alice, &bob, &carol];
    let first = pixels(8, 1200);
    let conv = group(&alice, "Board", &["bob"], Some(&first));
    world.settle(&all);
    // Carol was never in it: her device has no such conversation ...
    assert!(set(&carol, &conv, &pixels(9, 100)).is_err());
    // ... and an operation she signs herself, with its bytes, sealed to the members, changes nothing.
    let (her, hers) = (account("carol"), identity("carol"));
    let bytes = pixels(9, 100);
    let op = Group::new(id_of(&conv)).make_op(
        &hers,
        her,
        1,
        9_999,
        What::Picture(PictureRef::of(&bytes, "image/webp")),
    );
    let mut op = op;
    op.op.seq = 2;
    let op = chat_core::group::sign_op(&hers, op.op, her, 1);
    let forged = Message {
        id: [5; 16],
        conv: id_of(&conv),
        sent_ms: 9_999,
        body: Body::Picture(GroupPicture { op, bytes }),
    };
    let pins = [
        identity("alice").pinned(account("alice"), 1),
        identity("bob").pinned(account("bob"), 1),
    ];
    let body = chat_core::schema::pack(&chat_core::schema::ChatWire::Mail(
        seal::seal(&hers, her, 1, &pins, &forged, &[6; 64]).unwrap(),
    ))
    .unwrap();
    world.chain(|chain| {
        chain
            .send(her, vec![account("alice"), account("bob")], body)
            .unwrap()
    });
    world.settle(&all);
    for peer in [&alice, &bob] {
        assert_eq!(
            shown(peer, &conv),
            Some((hash_of(&first), first.clone())),
            "{}",
            peer.user
        );
        assert_eq!(changes(peer, &conv).len(), 1, "{}", peer.user);
    }

    // A member who was removed cannot either: not on his own device, which heard it ...
    alice.done("remove_members", (conv.clone(), names(&["bob"])));
    world.settle(&all);
    assert!(set(&bob, &conv, &pixels(10, 100))
        .unwrap_err()
        .contains("not a member"));
    assert!(bob
        .try_done("remove_group_picture", (conv.clone(),))
        .is_err());
    assert_eq!(shown(&alice, &conv).unwrap().0, hash_of(&first));
    assert_eq!(changes(&alice, &conv).len(), 1);
}

#[test]
fn nothing_of_a_requests_picture_is_shown_before_it_is_accepted() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let picture = pixels(11, 800);
    let conv = group(&alice, "Winners", &["bob"], Some(&picture));
    world.settle(&[&alice, &bob]);
    let line = bob.conv(&conv).unwrap();
    assert!(line.request && line.picture.is_none());
    assert!(bob.info(&conv).picture.is_none());
    assert!(bob
        .try_call::<_, Picture>("group_picture", (conv.clone(),))
        .unwrap_err()
        .contains("accept"));
    bob.done("accept_request", (conv.clone(),));
    assert_eq!(
        shown(&bob, &conv),
        Some((hash_of(&picture), picture.clone()))
    );
    // Declined: everything of it goes from the device.
    let other = group(&alice, "Again", &["bob"], Some(&picture));
    world.settle(&[&alice, &bob]);
    // (Alice is known now: it is no request; bob leaves it be.)
    assert_eq!(shown(&bob, &other).unwrap().0, hash_of(&picture));
}
