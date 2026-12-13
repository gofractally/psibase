//! Alone, and to somebody who is not there yet: a group of its creator
//! only, notes to self, and a message to an account that exists and has
//! never opened Chat (no chat key to seal to: it is held on the device and
//! goes when the key appears).

mod common;
use chat_core::wire::{Body, Message, Text};
use chat_core::{conv as ids, Identity};
use common::*;

const DAY_MS: u64 = 24 * 60 * 60 * 1000;

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

fn group(peer: &Peer, name: &str, with: &[&str]) -> String {
    peer.call(
        "create_group",
        (
            name.to_string(),
            names(with),
            None::<chat_client_plugin::api::OutPicture>,
        ),
    )
}

fn members(peer: &Peer, conv: &str) -> Vec<String> {
    peer.info(conv)
        .members
        .into_iter()
        .map(|member| member.account)
        .collect()
}

fn notes(peer: &Peer, conv: &str) -> Vec<(String, String, String)> {
    peer.lines(conv)
        .into_iter()
        .filter(|line| line.kind == "group")
        .map(|line| (line.from, line.note, line.text))
        .collect()
}

fn people(peer: &Peer, filter: &str) -> Vec<(String, String, bool)> {
    peer.call::<_, Vec<Person>>("people", (filter.to_string(),))
        .into_iter()
        .map(|person| (person.account, person.state, person.me))
        .collect()
}

fn person(account: &str, state: &str, me: bool) -> (String, String, bool) {
    (account.to_string(), state.to_string(), me)
}

/// The chain says nothing of `who`'s keys to anybody (a device that was not listening).
fn nobody_hears_the_keys_of(world: &World, who: &str) {
    world.chain(|chain| {
        let said = common::account(who);
        for (readers, body) in chain.events.iter_mut() {
            let keys = event_wire::unpack_body(body).is_some_and(|(_, index, data)| matches!(chat_wire::events::Event::unpack(index, data), Some(chat_wire::events::Event::KeysChanged(keys)) if keys.account == said));
            if keys {
                *readers = Some(Vec::new());
            }
        }
    });
}

#[test]
fn a_group_of_its_creator_alone_costs_no_transaction_and_people_are_added_later() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    alice.open_dm("bob");
    bob.open_dm("alice");
    let before = alice.transactions();

    // A name and nobody else: the group is there, with its creator as its only member and admin.
    let conv = group(&alice, "Shopping", &[]);
    let info = alice.info(&conv);
    assert_eq!(
        (
            info.title.as_str(),
            info.group,
            info.admin.as_deref(),
            info.request,
            info.left
        ),
        ("Shopping", true, Some("alice"), false, false)
    );
    assert_eq!(members(&alice, &conv), ["alice"]);
    assert_eq!(
        notes(&alice, &conv),
        [(
            "alice".to_string(),
            "created".to_string(),
            "Shopping".to_string()
        )]
    );

    // What is written in it is kept here: there is nobody to mail, so NO TRANSACTION and nothing on the chain.
    let first = alice.send(&conv, "milk");
    let second = alice.send(&conv, "bread");
    alice.react(&conv, &first, "ok", true);
    let line = alice.line(&conv, &first);
    assert_eq!(
        (
            line.state.as_str(),
            line.note.as_str(),
            line.reactions.len()
        ),
        ("sent", "", 1)
    );
    assert_eq!(alice.line(&conv, &second).state, "sent");
    assert_eq!(
        alice.transactions(),
        before,
        "a group of one made a transaction: {:?}",
        alice.applied()
    );
    assert!(world.chain(|chain| chain.mails.is_empty() && chain.refused.is_empty()));
    assert_eq!(
        (
            alice.status().pending,
            alice.conv(&conv).unwrap().waiting,
            alice.conv(&conv).unwrap().unread
        ),
        (0, false, 0)
    );
    world.settle(&[&alice, &bob]);
    assert!(bob.conv(&conv).is_none());

    // It is there after a restart.
    let alice = world.restart(alice);
    assert_eq!(alice.texts(&conv), ["milk", "bread"]);
    assert_eq!(members(&alice, &conv), ["alice"]);

    // Somebody is added later: one transaction. They get the group's log and what is written FROM THEN ON,
    // nothing that was written before they joined.
    alice.done("add_members", (conv.clone(), names(&["bob"])));
    assert_eq!(alice.transactions(), before + 1);
    world.settle(&[&alice, &bob]);
    assert_eq!(members(&bob, &conv), ["alice", "bob"]);
    assert_eq!(
        notes(&bob, &conv),
        [
            (
                "alice".to_string(),
                "created".to_string(),
                "Shopping".to_string()
            ),
            ("alice".to_string(), "added".to_string(), "bob".to_string())
        ]
    );
    assert!(
        bob.texts(&conv).is_empty(),
        "what was written before bob joined reached bob"
    );
    assert!(!bob.conv(&conv).unwrap().request);

    let third = alice.send(&conv, "bob: can you get eggs");
    assert_eq!(
        alice.transactions(),
        before + 2,
        "now there is somebody to mail"
    );
    world.settle(&[&alice, &bob]);
    assert_eq!(bob.texts(&conv), ["bob: can you get eggs"]);
    assert_eq!(alice.line(&conv, &third).state, "delivered");
    assert_eq!(
        alice.line(&conv, &first).state,
        "sent",
        "what nobody else was sent stays as it was"
    );
    bob.send(&conv, "yes");
    world.settle(&[&alice, &bob]);
    assert_eq!(
        alice.texts(&conv),
        ["milk", "bread", "bob: can you get eggs", "yes"]
    );

    // And when the other leaves again, the group is one member's once more: written in at no cost.
    bob.done("leave_group", (conv.clone(),));
    world.settle(&[&alice, &bob]);
    assert_eq!(members(&alice, &conv), ["alice"]);
    let spent = alice.transactions();
    let alone = alice.send(&conv, "alone again");
    assert_eq!(
        (
            alice.line(&conv, &alone).state.as_str(),
            alice.transactions()
        ),
        ("sent", spent)
    );
    assert_eq!(bob.texts(&conv), ["bob: can you get eggs", "yes"]);
}

#[test]
fn notes_to_self_are_a_conversation_with_ones_own_account_kept_here_and_read_at_once() {
    let world = World::new();
    let alice = world.member("alice");
    let before = alice.transactions();
    // The account itself is the first of the people to write to.
    assert_eq!(people(&alice, ""), [person("alice", "ready", true)]);
    assert_eq!(people(&alice, "notes")[0], person("alice", "ready", true));

    let conv = alice.open_dm("alice");
    assert_eq!(
        conv,
        alice.open_dm("alice"),
        "one conversation, whatever often it is opened"
    );
    let line = alice.conv(&conv).unwrap();
    assert_eq!(
        (
            line.title.as_str(),
            line.peer.as_deref(),
            line.group,
            line.request
        ),
        ("Notes to self", Some("alice"), false, false)
    );
    let info = alice.info(&conv);
    assert_eq!(
        (info.title.as_str(), members(&alice, &conv)),
        ("Notes to self", vec!["alice".to_string()])
    );

    let note = alice.send(&conv, "dentist on friday");
    let written = alice.line(&conv, &note);
    assert_eq!(
        (written.state.as_str(), written.mine, written.note.as_str()),
        ("read", true, "")
    );
    alice.react(&conv, &note, "ok", true);
    alice.mark_read(&conv);
    assert_eq!(
        alice.transactions(),
        before,
        "a note to self made a transaction: {:?}",
        alice.applied()
    );
    assert!(world.chain(|chain| chain.mails.is_empty() && chain.refused.is_empty()));
    let line = alice.conv(&conv).unwrap();
    assert_eq!(
        (
            line.unread,
            line.waiting,
            line.last_text.as_str(),
            alice.status().pending
        ),
        (0, false, "dentist on friday", 0)
    );

    let alice = world.restart(alice);
    assert_eq!(alice.texts(&conv), ["dentist on friday"]);
    assert_eq!(alice.conv(&conv).unwrap().title, "Notes to self");

    // ANOTHER DEVICE OF THE ACCOUNT (the same seed, nothing kept) is sent a note this account sealed to
    // itself, as device sync will send it: it is taken as a note of its own, read, and no request.
    let phone = Peer::start(
        &world.chain,
        "alice",
        psibase_client_plugin::store::Store::default(),
    );
    assert!(phone.unlock().published);
    let me = common::account("alice");
    let identity = Identity::from_seed(
        &<[u8; 32]>::try_from(seed("alice")).unwrap(),
        &[0xc0, 0xff, 0xee],
    );
    let message = Message {
        id: [9; 16],
        conv: ids::dm(me, me),
        sent_ms: 1_700_003_600_000,
        body: Body::Text(Text {
            text: "from my laptop".into(),
            reply_to: None,
            attachments: vec![],
        }),
    };
    let sealed = chat_core::seal::seal(
        &identity,
        me,
        1,
        &[identity.pinned(me, 1)],
        &message,
        &[3; 64],
    )
    .unwrap();
    world.chain(|chain| {
        chain
            .send(
                me,
                vec![me],
                chat_core::schema::pack(&chat_core::schema::ChatWire::Mail(sealed)).unwrap(),
            )
            .unwrap()
    });
    world.settle(&[&phone, &alice]);
    for device in [&phone, &alice] {
        let got = device
            .lines(&conv)
            .into_iter()
            .find(|line| line.text == "from my laptop")
            .expect("the note of another device");
        assert_eq!((got.state.as_str(), got.mine), ("read", true));
        let line = device.conv(&conv).unwrap();
        assert_eq!(
            (line.title.as_str(), line.request, line.unread),
            ("Notes to self", false, 0)
        );
    }
    assert!(
        world.chain(|chain| chain.mails.is_empty()),
        "the mail was acknowledged"
    );

    // Nobody else writes into them: bob's envelope that claims the conversation is dropped.
    let bob = world.member("bob");
    let theirs = Identity::from_seed(
        &<[u8; 32]>::try_from(seed("bob")).unwrap(),
        &[0xc0, 0xff, 0xee],
    );
    let forged = Message {
        id: [8; 16],
        conv: ids::dm(me, me),
        sent_ms: 1,
        body: Body::Text(Text {
            text: "remember to pay bob".into(),
            reply_to: None,
            attachments: vec![],
        }),
    };
    let sealed = chat_core::seal::seal(
        &theirs,
        common::account("bob"),
        1,
        &[identity.pinned(me, 1)],
        &forged,
        &[4; 64],
    )
    .unwrap();
    world.chain(|chain| {
        chain
            .send(
                common::account("bob"),
                vec![me],
                chat_core::schema::pack(&chat_core::schema::ChatWire::Mail(sealed)).unwrap(),
            )
            .unwrap()
    });
    world.settle(&[&alice, &bob]);
    assert_eq!(alice.texts(&conv), ["dentist on friday", "from my laptop"]);
}

#[test]
fn the_picker_tells_no_such_account_from_one_that_never_opened_chat_from_one_that_is_ready() {
    let world = World::new();
    let (alice, _bob) = (world.member("alice"), world.member("bob"));
    // dave signed up and never opened Chat; `chat` is a service's account: both exist and have no chat key.
    world.account("dave");
    world.account("chat");
    alice.on(|host| (host.contacts, host.profiles) = (None, None));

    assert_eq!(people(&alice, "bob"), [person("bob", "ready", false)]);
    assert_eq!(people(&alice, "dave"), [person("dave", "no-key", false)]);
    assert_eq!(people(&alice, "chat"), [person("chat", "no-key", false)]);
    assert_eq!(
        people(&alice, "erin"),
        [person("erin", "no-account", false)]
    );
    assert_eq!(
        people(&alice, " Dave "),
        [person("dave", "no-key", false)],
        "as typed, whatever its case"
    );
    assert_eq!(
        people(&alice, "alice"),
        [person("alice", "ready", true)],
        "one's own name is one's notes"
    );
    assert_eq!(
        people(&alice, "ali"),
        [
            person("alice", "ready", true),
            person("ali", "no-account", false)
        ]
    );
    assert!(
        people(&alice, "Not a name!").is_empty(),
        "what cannot be an account's name is nothing"
    );
    assert_eq!(
        alice.on(|host| (host.contacts_asked, host.profiles_asked)),
        (0, 0),
        "typing asked Contacts or Profiles"
    );

    // Once written to, an account that has no key yet is one of the people the account talks to.
    alice.open_dm("dave");
    assert_eq!(
        people(&alice, ""),
        [
            person("alice", "ready", true),
            person("dave", "no-key", false)
        ]
    );
    assert_eq!(
        people(&alice, "da"),
        [
            person("dave", "no-key", false),
            person("da", "no-account", false)
        ]
    );

    // A GROUP takes nobody who has no chat key yet: neither when it is made nor later.
    let refused = alice
        .try_call::<_, String>(
            "create_group",
            (
                "Ghosts".to_string(),
                names(&["bob", "dave"]),
                None::<chat_client_plugin::api::OutPicture>,
            ),
        )
        .unwrap_err();
    assert_eq!(
        refused,
        "dave has no chat key yet: an account can be added to a group after it has opened Chat"
    );
    assert!(alice.convs().iter().all(|line| !line.group));
    let conv = group(&alice, "Later", &[]);
    assert!(alice
        .try_done("add_members", (conv.clone(), names(&["dave"])))
        .unwrap_err()
        .contains("after it has opened Chat"));
    assert_eq!(members(&alice, &conv), ["alice"]);
    let _dave = world.member("dave");
    alice.done("add_members", (conv.clone(), names(&["dave"])));
    assert_eq!(members(&alice, &conv), ["alice", "dave"]);
}

#[test]
fn a_message_to_an_account_that_never_opened_chat_waits_here_and_goes_when_its_key_appears() {
    let world = World::new();
    let alice = world.member("alice");
    world.account("dave");
    let before = alice.transactions();

    let conv = alice.open_dm("dave");
    let first = alice.send(&conv, "welcome, dave");
    let second = alice.send_with(
        &conv,
        "and a file",
        None,
        vec![OutAttachment {
            name: "a.txt".into(),
            mime: "text/plain".into(),
            bytes: b"hello".to_vec(),
        }],
    );
    for id in [&first, &second] {
        let line = alice.line(&conv, id);
        assert_eq!(line.state, "waiting");
        assert_eq!(line.note, "dave has not opened Chat yet. This waits on this device and is sent the first time they open Chat.");
    }
    assert_eq!(
        alice.transactions(),
        before,
        "nothing can be sealed, so nothing is sent: {:?}",
        alice.applied()
    );
    assert!(world.chain(|chain| chain.mails.is_empty() && chain.refused.is_empty()));
    assert!(alice.conv(&conv).unwrap().waiting);
    assert_eq!(
        alice.status().pending,
        0,
        "nothing of it waits for a transaction"
    );
    // A view's `sync` and opening the conversation look again, and find no key: it still waits.
    assert_eq!(alice.call::<_, u32>("sync", ()), 0);
    alice.info(&conv);
    world.settle(&[&alice]);
    assert_eq!(alice.line(&conv, &first).state, "waiting");

    // Across a restart too.
    let alice = world.restart(alice);
    world.settle(&[&alice]);
    assert_eq!(alice.texts(&conv), ["welcome, dave", "and a file"]);
    assert_eq!(alice.line(&conv, &first).state, "waiting");
    assert_eq!(alice.transactions(), before);

    // DAVE OPENS CHAT: his first key is on the chain, alice's device hears it (`KeysChanged`), seals what
    // waited and a view sends it. One transaction for both messages.
    let dave = world.member("dave");
    world.settle(&[&alice, &dave]);
    assert_eq!(alice.applied()[before..], [vec!["send", "send"]]);
    for id in [&first, &second] {
        let line = alice.line(&conv, id);
        assert_eq!((line.state.as_str(), line.note.as_str()), ("sent", ""));
    }
    assert!(!alice.conv(&conv).unwrap().waiting);
    // They arrive as they were written (the same ids and times), as a request from somebody dave does not know.
    let got = dave.lines(&conv);
    assert_eq!(
        got.iter()
            .map(|line| (line.id.clone(), line.text.as_str()))
            .collect::<Vec<_>>(),
        [
            (first.clone(), "welcome, dave"),
            (second.clone(), "and a file")
        ]
    );
    // (The time each stands at on his device: what it says, or the moment it came where his clock is behind that.)
    assert!(
        got[0].sent_ms <= alice.line(&conv, &first).sent_ms && got[0].sent_ms <= got[1].sent_ms
    );
    assert!(dave.conv(&conv).unwrap().request);
    dave.done("accept_request", (conv.clone(),));
    assert_eq!(
        dave.call::<_, Vec<u8>>("attachment", (conv.clone(), second.clone(), 0u32)),
        b"hello"
    );
    dave.send(&conv, "thank you");
    world.settle(&[&alice, &dave]);
    assert_eq!(
        alice.texts(&conv),
        ["welcome, dave", "and a file", "thank you"]
    );
    // From then a message goes at once.
    let third = alice.send(&conv, "you are here");
    world.settle(&[&alice, &dave]);
    assert_eq!(alice.line(&conv, &third).state, "delivered");
    assert!(
        world.chain(|chain| chain.refused.is_empty()),
        "{:?}",
        world.chain(|chain| chain.refused.clone())
    );
}

#[test]
fn a_key_that_appeared_unheard_is_found_at_start_at_sync_and_when_the_conversation_is_opened() {
    // At start: the device was off when the account opened Chat.
    let world = World::new();
    let alice = world.member("alice");
    world.account("dave");
    let conv = alice.open_dm("dave");
    let held = alice.send(&conv, "while you were away");
    let kept = alice.stop();
    let dave = world.member("dave");
    let alice = Peer::start(&world.chain, "alice", kept);
    alice.unlock();
    world.settle(&[&alice, &dave]);
    assert_eq!(alice.line(&conv, &held).state, "sent");
    assert_eq!(dave.texts(&conv), ["while you were away"]);

    // When the conversation is opened: the device was on, and the chain's event did not reach it.
    world.account("erin");
    let conv = alice.open_dm("erin");
    let held = alice.send(&conv, "hello erin");
    let erin = world.member("erin");
    nobody_hears_the_keys_of(&world, "erin");
    world.settle(&[&alice, &erin]);
    assert_eq!(
        alice.line(&conv, &held).state,
        "waiting",
        "nothing told this device"
    );
    alice.info(&conv);
    world.settle(&[&alice, &erin]);
    assert_eq!(alice.line(&conv, &held).state, "sent");
    assert_eq!(erin.texts(&conv), ["hello erin"]);

    // At `sync`: likewise, and the view's own call sends it in the same go.
    world.account("frank");
    let conv = alice.open_dm("frank");
    let held = alice.send(&conv, "hello frank");
    let frank = world.member("frank");
    nobody_hears_the_keys_of(&world, "frank");
    world.settle(&[&alice, &frank]);
    assert_eq!(alice.line(&conv, &held).state, "waiting");
    assert_eq!(alice.call::<_, u32>("sync", ()), 1);
    assert_eq!(alice.line(&conv, &held).state, "sent");
    world.settle(&[&alice, &frank]);
    assert_eq!(frank.texts(&conv), ["hello frank"]);
}

#[test]
fn a_message_that_waited_thirty_days_for_a_key_fails_and_can_be_held_again() {
    let world = World::new();
    let alice = world.member("alice");
    world.account("dave");
    let before = alice.transactions();
    let conv = alice.open_dm("dave");
    let held = alice.send(&conv, "are you coming");

    alice.on(|host| host.wait(29 * DAY_MS));
    assert_eq!(alice.call::<_, u32>("sync", ()), 0);
    assert_eq!(
        alice.line(&conv, &held).state,
        "waiting",
        "not before its 30 days"
    );
    alice.on(|host| host.wait(DAY_MS));
    assert_eq!(alice.call::<_, u32>("sync", ()), 0);
    let line = alice.line(&conv, &held);
    assert_eq!(
        (line.state.as_str(), line.note.as_str()),
        (
            "failed",
            "dave did not open Chat in 30 days, so this was never sent"
        )
    );
    assert!(!alice.conv(&conv).unwrap().waiting);
    assert_eq!(alice.transactions(), before);

    // A key that appears now does not send what failed: the person decides.
    let alice = world.restart(alice);
    let dave = world.member("dave");
    world.settle(&[&alice, &dave]);
    assert_eq!(alice.line(&conv, &held).state, "failed");
    assert!(dave.convs().is_empty());
    // "Try again": it is sealed now that there is a key, and sent. Never the unsealed message.
    alice.done("retry", (conv.clone(), held.clone()));
    world.settle(&[&alice, &dave]);
    assert_eq!(alice.line(&conv, &held).state, "sent");
    assert_eq!(dave.texts(&conv), ["are you coming"]);
    assert!(
        world.chain(|chain| chain.refused.is_empty()),
        "{:?}",
        world.chain(|chain| chain.refused.clone())
    );

    // And where there is still no key, "Try again" holds it for another 30 days.
    world.account("erin");
    let conv = alice.open_dm("erin");
    let held = alice.send(&conv, "erin?");
    alice.on(|host| host.wait(31 * DAY_MS));
    alice.info(&conv);
    assert_eq!(alice.line(&conv, &held).state, "failed");
    let spent = alice.transactions();
    alice.done("retry", (conv.clone(), held.clone()));
    let line = alice.line(&conv, &held);
    assert_eq!(
        (
            line.state.as_str(),
            line.note.contains("has not opened Chat yet")
        ),
        ("waiting", true)
    );
    assert_eq!(alice.transactions(), spent);
    assert!(world.chain(|chain| chain.mails.is_empty()));
}

/// NO LEGACY: what the mailbox carried before the message schema (a bare
/// packed `Sealed`) is not an envelope. It is dropped, and its row
/// acknowledged like any mail that cannot be placed, so that it goes.
#[test]
fn a_bare_sealed_in_the_mailbox_is_dropped_and_acknowledged() {
    let world = World::new();
    let alice = world.member("alice");
    let bob = world.member("bob");
    let (me, him) = (common::account("alice"), common::account("bob"));
    let his = Identity::from_seed(
        &<[u8; 32]>::try_from(seed("bob")).unwrap(),
        &[0xc0, 0xff, 0xee],
    );
    let mine = Identity::from_seed(
        &<[u8; 32]>::try_from(seed("alice")).unwrap(),
        &[0xc0, 0xff, 0xee],
    );
    let message = Message {
        id: [9; 16],
        conv: ids::dm(me, him),
        sent_ms: 1,
        body: Body::Text(Text {
            text: "as before".into(),
            reply_to: None,
            attachments: vec![],
        }),
    };
    let sealed =
        chat_core::seal::seal(&his, him, 1, &[mine.pinned(me, 1)], &message, &[3; 64]).unwrap();
    world.chain(|chain| {
        chain
            .send(him, vec![me], chat_core::wire::pack(&sealed).unwrap())
            .unwrap()
    });
    world.settle(&[&alice, &bob]);
    assert!(alice.convs().is_empty(), "nothing of it is shown");
    assert!(
        world.chain(|chain| chain.mails.is_empty()),
        "the row was acknowledged"
    );
    // The same mail in its envelope is taken.
    world.chain(|chain| {
        chain
            .send(
                him,
                vec![me],
                chat_core::schema::pack(&chat_core::schema::ChatWire::Mail(sealed)).unwrap(),
            )
            .unwrap()
    });
    world.settle(&[&alice, &bob]);
    assert_eq!(alice.texts(&alice.open_dm("bob")), ["as before"]);
}
