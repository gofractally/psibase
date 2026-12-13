//! What stays on the device, strangers, and keys that change.

mod common;
use chat_core::schema::{self, ChatWire};
use chat_core::wire::{Body, Message, Text};
use common::*;
use psibase_client_plugin::store::Store;

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|window| window == needle)
}

fn two() -> (World, Peer, Peer, String) {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = alice.open_dm("bob");
    bob.open_dm("alice");
    (world, alice, bob, conv)
}

#[test]
fn everything_is_there_after_a_restart_and_the_rows_are_ciphertext_to_any_other_vault() {
    let (world, alice, bob, conv) = two();
    let sent = alice.send(&conv, "the plan is in the drawer");
    world.settle(&[&bob, &alice]);
    let reply = bob.send(&conv, "understood, burning it");
    world.settle(&[&bob, &alice]);
    alice.react(&conv, &reply, "ok", true);
    alice.done(
        "set_draft",
        (conv.clone(), "a draft about the drawer".to_string()),
    );
    world.settle(&[&bob, &alice]);
    let (lines, line) = (alice.lines(&conv), alice.conv(&conv).unwrap());
    assert_eq!(alice.info(&conv).draft, "a draft about the drawer");

    // What the host kept: no text, no account, no conversation id in any row of any table.
    let kept: Store = alice.stop();
    let conv_bytes = psio::hex::from_hex(&conv).unwrap();
    let mut rows = 0;
    for (table, content) in &kept.tables {
        for (key, value) in content {
            rows += 1;
            for bytes in [key, value] {
                for needle in [
                    &b"drawer"[..],
                    b"burning",
                    b"bob",
                    &account("bob").to_le_bytes(),
                    &conv_bytes,
                    &psio::hex::from_hex(&sent).unwrap(),
                ] {
                    assert!(
                        !contains(bytes, needle),
                        "a row of {table} shows {needle:?}"
                    );
                }
            }
        }
    }
    assert!(rows > 10, "{rows} rows");

    // A device whose vault was opened with ANOTHER passkey, over the same rows: Chat does not open on it.
    let other = Peer::start(&world.chain, "alice", kept.clone());
    other.on(|host| host.vault = Vault::Open([3; 32]));
    assert_eq!(other.open().keys, "other-passkey");
    assert!(other
        .try_call::<_, Vec<ConvLine>>("conversations", (psibase_client_plugin::Page::first(5),))
        .is_err());
    assert!(other
        .try_call::<_, ConvInfo>("conversation", (conv.clone(),))
        .is_err());
    drop(other);
    // And the key that vault would give opens none of the rows.
    let theirs = Who::of(account("alice"), 1, [3; 32], chain_id()).store_key();
    assert_ne!(theirs.bytes(), who("alice").store_key().bytes());

    // With the account's passkey: as it was.
    let alice = Peer::start(&world.chain, "alice", kept);
    assert_eq!(alice.open().keys, "ready");
    assert_eq!(alice.lines(&conv), lines);
    assert_eq!(alice.conv(&conv).unwrap(), line);
    assert_eq!(alice.info(&conv).draft, "a draft about the drawer");
    alice.done("set_draft", (conv.clone(), String::new()));
    let alice = world.restart(alice);
    assert_eq!(alice.info(&conv).draft, "");
    // And it goes on: the receipts and the replay set were kept too.
    // (A line stands at the time its sender's clock says: the two clocks agree, as real ones do.)
    alice.level_with(&bob);
    bob.level_with(&alice);
    let again = bob.send(&conv, "done");
    world.settle(&[&bob, &alice]);
    assert_eq!(
        alice.texts(&conv),
        [
            "the plan is in the drawer",
            "understood, burning it",
            "done"
        ]
    );
    assert_eq!(bob.line(&conv, &again).state, "delivered");
}

#[test]
fn a_strangers_message_is_a_request_with_no_attachment_and_no_receipt_until_it_is_accepted() {
    let world = World::new();
    let (bob, carol) = (world.member("bob"), world.member("carol"));
    let conv = carol.open_dm("bob");
    let note = OutAttachment {
        name: "offer.pdf".to_string(),
        mime: "application/pdf".to_string(),
        bytes: vec![9u8; 300],
    };
    let id = carol.send_with(&conv, "you do not know me", None, vec![note]);
    let before = bob.transactions();
    world.settle(&[&bob, &carol]);

    let line = bob.conv(&conv).unwrap();
    assert!(line.request && line.unread == 1, "{line:?}");
    let got = bob.line(&conv, &id);
    assert_eq!(got.text, "you do not know me");
    assert!(
        got.attachments.is_empty(),
        "nothing of a stranger's is offered to be opened"
    );
    assert!(bob
        .try_call::<_, Vec<u8>>("attachment", (conv.clone(), id.clone(), 0u32))
        .is_err());
    assert_eq!(
        bob.applied()[before..],
        [vec!["ack"]],
        "the mail is acknowledged, and nothing tells the stranger"
    );
    bob.mark_read(&conv);
    world.settle(&[&bob, &carol]);
    assert_eq!(
        bob.transactions() - before,
        1,
        "reading a request sends nothing either"
    );
    assert_eq!(carol.line(&conv, &id).state, "sent");
    assert!(
        bob.try_send(&conv, "who are you").is_err(),
        "a request is answered by accepting it"
    );

    bob.done("accept_request", (conv.clone(),));
    let line = bob.conv(&conv).unwrap();
    assert!(!line.request);
    assert_eq!(bob.line(&conv, &id).attachments.len(), 1);
    assert_eq!(
        bob.call::<_, Vec<u8>>("attachment", (conv.clone(), id.clone(), 0u32)),
        vec![9u8; 300]
    );
    // It stays accepted, and receipts go from now on.
    let bob = world.restart(bob);
    assert!(!bob.conv(&conv).unwrap().request);
    let next = carol.send(&conv, "thanks");
    world.settle(&[&bob, &carol]);
    assert_eq!(carol.line(&conv, &next).state, "delivered");
}

#[test]
fn a_declined_request_is_deleted_and_what_comes_later_is_dropped_until_the_user_writes_first() {
    let world = World::new();
    let (bob, carol) = (world.member("bob"), world.member("carol"));
    let conv = carol.open_dm("bob");
    carol.send(&conv, "buy now");
    world.settle(&[&bob, &carol]);
    assert!(bob.try_done("decline_request", ("00".repeat(16),)).is_err());
    bob.done("decline_request", (conv.clone(),));
    assert!(bob.convs().is_empty());
    carol.send(&conv, "last chance");
    world.settle(&[&bob, &carol]);
    assert!(
        bob.convs().is_empty(),
        "nothing of a declined conversation shows"
    );
    assert!(
        world.chain(|chain| chain.mails.is_empty()),
        "and its mail is acknowledged"
    );
    let bob = world.restart(bob);
    assert!(bob.convs().is_empty());
    // The user opens the conversation: that takes the decline back.
    assert_eq!(bob.open_dm("carol"), conv);
    carol.send(&conv, "hello again");
    world.settle(&[&bob, &carol]);
    assert_eq!(bob.texts(&conv), ["hello again"]);
    assert!(!bob.conv(&conv).unwrap().request);
}

#[test]
fn a_key_that_changes_is_said_in_the_conversation_until_acknowledged_and_a_lower_version_is_refused(
) {
    let (world, alice, bob, conv) = two();
    alice.send(&conv, "hello");
    world.settle(&[&bob, &alice]);
    assert!(!alice.conv(&conv).unwrap().safety_changed);
    let old = world.chain(|chain| chain.roots[&account("bob")]);

    // Bob's account is recovered with ANOTHER PASSKEY on a new device: the platform publishes the roots of
    // that passkey's vault, at the next version. (Chat publishes nothing.)
    world.chain(|chain| chain.roots.insert(account("bob"), (2, [4; 32])));
    let bob2 = Peer::start(&world.chain, "bob", Store::default());
    bob2.on(|host| host.vault = Vault::Open([4; 32]));
    let status = bob2.open();
    assert_eq!((status.keys.as_str(), status.key_version), ("ready", 2));
    // Alice's device looks at the roots of those it has pinned when it starts, and when mail under a version
    // it has not seen arrives.
    let alice = world.restart(alice);
    world.settle(&[&alice, &bob, &bob2]);

    let line = alice.conv(&conv).unwrap();
    assert!(line.safety_changed, "{line:?}");
    assert!(alice.info(&conv).safety_changed);
    let notes: Vec<MessageLine> = alice
        .lines(&conv)
        .into_iter()
        .filter(|line| line.kind == "safety")
        .collect();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].from, "bob");

    // What the new key signs is read; what the old one signs is not any more.
    bob2.open_dm("alice");
    // (A line stands at the time its sender's clock says: the new device's agrees with hers, as real ones do.)
    bob2.level_with(&alice);
    alice.level_with(&bob2);
    bob2.send(&conv, "new phone");
    world.settle(&[&alice, &bob2]);
    assert_eq!(alice.texts(&conv), ["hello", "new phone"]);
    // The old device: its vault is of the passkey before. Started again, Chat does not open on it.
    let bob = Peer::start(&world.chain, "bob", bob.stop());
    assert_eq!(bob.open().keys, "other-passkey");
    assert!(
        bob.try_send(&conv, "old phone").is_err(),
        "the old device's keys are not the account's any more"
    );

    // A node says the OLD row again (version 1): refused, the pin stays.
    world.chain(|chain| chain.roots.insert(account("bob"), old));
    let alice = world.restart(alice);
    world.settle(&[&alice]);
    world.chain(|chain| chain.roots.insert(account("bob"), (2, [4; 32])));
    assert_eq!(
        alice
            .lines(&conv)
            .iter()
            .filter(|line| line.kind == "safety")
            .count(),
        1
    );
    alice.send(&conv, "to the new key");
    world.settle(&[&alice, &bob2]);
    assert_eq!(
        bob2.texts(&conv),
        ["new phone", "to the new key"],
        "sealed to version 2 still"
    );

    // The user has seen it.
    alice.done("acknowledge_safety", (conv.clone(),));
    assert!(!alice.conv(&conv).unwrap().safety_changed);
    let alice = world.restart(alice);
    assert!(!alice.conv(&conv).unwrap().safety_changed);
    assert_eq!(
        alice
            .lines(&conv)
            .iter()
            .filter(|line| line.kind == "safety")
            .count(),
        1,
        "the line stays in the thread"
    );
}

#[test]
fn people_are_those_the_user_talks_to_what_contacts_resolves_and_the_account_typed() {
    let (world, alice, _bob, _conv) = two();
    let _carol = world.member("carol");
    alice.on(|host| {
        host.contacts
            .as_mut()
            .unwrap()
            .insert("sis".to_string(), "carol".to_string());
        host.profiles
            .as_mut()
            .unwrap()
            .insert("bob".to_string(), "Bob B.".to_string());
    });
    // The account itself first ("Notes to self"), then the people it talks to.
    let all: Vec<Person> = alice.call("people", (String::new(),));
    assert_eq!(
        all.iter()
            .map(|person| (person.account.as_str(), person.me))
            .collect::<Vec<_>>(),
        [("alice", true), ("bob", false)]
    );
    assert_eq!(
        (
            all[1].name.as_str(),
            all[1].avatar.as_str(),
            all[1].state.as_str()
        ),
        ("Bob B.", "/avatar/bob", "ready")
    );
    let found: Vec<Person> = alice.call("people", ("sis".to_string(),));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (
            found[0].account.as_str(),
            found[0].nickname.as_str(),
            found[0].state.as_str()
        ),
        ("carol", "sis", "ready")
    );
    let typed: Vec<Person> = alice.call("people", ("carol".to_string(),));
    assert_eq!(
        typed
            .iter()
            .map(|person| (person.account.as_str(), person.state.as_str()))
            .collect::<Vec<_>>(),
        [("carol", "ready")]
    );
    // A name nobody has is said to be no account, and is nobody to write to.
    let nobody: Vec<Person> = alice.call("people", ("dave".to_string(),));
    assert_eq!(
        nobody
            .iter()
            .map(|person| (person.account.as_str(), person.state.as_str()))
            .collect::<Vec<_>>(),
        [("dave", "no-account")]
    );
    // Contacts and Profiles refuse (the user took Chat's permission back): the list is what Chat knows itself,
    // and after that one refusal typing does not ask Contacts again.
    alice.on(|host| (host.contacts, host.profiles) = (None, None));
    let own: Vec<Person> = alice.call("people", ("bo".to_string(),));
    assert_eq!(
        own.iter()
            .map(|person| (person.account.as_str(), person.state.as_str()))
            .collect::<Vec<_>>(),
        [("bob", "ready"), ("bo", "no-account")]
    );
    let asked = alice.on(|host| host.contacts_asked);
    let typed: Vec<Person> = alice.call("people", ("carol".to_string(),));
    assert_eq!(
        typed
            .iter()
            .map(|person| person.account.as_str())
            .collect::<Vec<_>>(),
        ["carol"],
        "the exact name is still found"
    );
    assert_eq!(
        alice.on(|host| host.contacts_asked),
        asked,
        "Contacts was asked again after it refused"
    );
}

/// TYPING NEVER RAISES CONTACTS' QUESTION (2026-12-12: a new account's first key in "New message" put Contacts'
/// sheet over the page). Until the user has let Chat look names up, `people` does not ask Contacts to resolve
/// anything; only `people_in_contacts`, the user's own press, does, and its refusal is the caller's.
#[test]
fn contacts_is_asked_to_resolve_only_once_allowed_or_on_the_users_own_press() {
    let world = World::new();
    let alice = world.member("alice");
    let _carol = world.member("carol");
    alice.on(|host| (host.contacts, host.profiles) = (None, None));
    assert!(!alice.call::<_, bool>("contacts_lookup", ()));
    for typed in ["s", "si", "sis"] {
        let found: Vec<Person> = alice.call("people", (typed.to_string(),));
        assert_eq!(
            found
                .iter()
                .map(|person| (person.account.as_str(), person.state.as_str()))
                .collect::<Vec<_>>(),
            [(typed, "no-account")],
            "only that no account has this name"
        );
    }
    // The exact account name needs no Contacts at all: Chat's own service says whether it has a chat key.
    let exact: Vec<Person> = alice.call("people", ("carol".to_string(),));
    assert_eq!(
        exact
            .iter()
            .map(|person| (person.account.as_str(), person.state.as_str()))
            .collect::<Vec<_>>(),
        [("carol", "ready")]
    );
    assert_eq!(
        alice.on(|host| host.contacts_asked),
        0,
        "typing asked Contacts to resolve a name"
    );
    // Nor does a key raise Profiles' question ("may Chat show names and pictures?"): a new account, which talks
    // to nobody yet, is not asked it on the way to its first message. It is asked for the people the account
    // talks to (the list read with no filter), and once Profiles answered, typed names have their faces too.
    assert_eq!(
        alice.on(|host| host.profiles_asked),
        0,
        "typing asked Profiles"
    );
    assert_eq!(
        alice
            .call::<_, Vec<Person>>("people", (String::new(),))
            .iter()
            .map(|person| person.account.as_str())
            .collect::<Vec<_>>(),
        ["alice"],
        "only the account itself"
    );
    assert_eq!(
        alice.on(|host| host.profiles_asked),
        0,
        "nobody else to show, and Profiles was asked"
    );
    alice.open_dm("carol");
    let _: Vec<Person> = alice.call("people", ("carol".to_string(),));
    assert_eq!(
        alice.on(|host| host.profiles_asked),
        0,
        "typing asked Profiles"
    );
    alice.on(|host| host.profiles = Some([("carol".to_string(), "Carol C.".to_string())].into()));
    let own: Vec<Person> = alice.call("people", (String::new(),));
    assert_eq!(
        own.iter()
            .map(|person| (person.account.as_str(), person.name.as_str()))
            .collect::<Vec<_>>(),
        [("alice", ""), ("carol", "Carol C.")]
    );
    assert_eq!(alice.on(|host| host.profiles_asked), 1);

    // The press: Contacts is asked, and (not allowed) its refusal comes back as it is.
    let refused = alice
        .try_call::<_, Vec<Person>>("people_in_contacts", ("sis".to_string(),))
        .unwrap_err();
    assert!(refused.starts_with("needs-user: contacts "), "{refused}");
    assert_eq!(alice.on(|host| host.contacts_asked), 1);
    assert!(
        alice
            .try_call::<_, Vec<Person>>("people_in_contacts", ("  ".to_string(),))
            .is_err(),
        "nothing typed is nothing to look up"
    );
    // Typing after the refusal asks nothing again.
    let _: Vec<Person> = alice.call("people", ("sis".to_string(),));
    assert_eq!(
        alice.on(|host| host.contacts_asked),
        1,
        "typing asked Contacts again after the refusal"
    );
    assert!(!alice.call::<_, bool>("contacts_lookup", ()));

    // The user allowed it (in Contacts' own view) on a later press: found, and from then typing finds it too.
    alice.on(|host| host.contacts = Some([("sis".to_string(), "carol".to_string())].into()));
    let found: Vec<Person> = alice.call("people_in_contacts", ("Sis".to_string(),));
    assert_eq!(
        found
            .iter()
            .map(|person| (person.account.as_str(), person.nickname.as_str()))
            .collect::<Vec<_>>(),
        [("carol", "sis")]
    );
    assert!(alice.call::<_, bool>("contacts_lookup", ()));
    let typed: Vec<Person> = alice.call("people", ("sis".to_string(),));
    assert_eq!(
        typed
            .iter()
            .map(|person| person.account.as_str())
            .collect::<Vec<_>>(),
        ["carol"]
    );

    // Another start of the plugin, already allowed: typing finds the nickname with no press.
    let alice = world.restart(alice);
    alice.on(|host| host.contacts = Some([("sis".to_string(), "carol".to_string())].into()));
    let typed: Vec<Person> = alice.call("people", ("sis".to_string(),));
    assert_eq!(
        typed
            .iter()
            .map(|person| person.account.as_str())
            .collect::<Vec<_>>(),
        ["carol"]
    );
}
