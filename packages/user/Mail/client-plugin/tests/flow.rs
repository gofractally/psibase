//! Mail's plugin end to end between two accounts, over a played world
//! (`common`): what one press on Send does, what the other account's inbox
//! then shows, a reply, and who is refused.

mod common;

use common::pen::{box_asks, store_asks};
use common::{World, APP};
use mail_client_plugin::api::{self, sent, Outbox};
use mail_client_plugin::{may_call, notify_action, read_noticed, read_notices};

#[test]
fn a_letter_goes_from_one_account_to_another_and_is_answered() {
    let mut world = World::with(&["alice", "bob", "carol"]);

    // Nothing yet: an empty inbox asks the vault nothing and sends nothing.
    let empty = world.inbox("bob");
    assert_eq!((empty.letters.len(), empty.unopened), (0, 0));
    assert_eq!(world.count("vault"), 0);
    assert_eq!(world.count("tx"), 0);

    // ONE PRESS ON SEND: exactly one notice on the chain and one file in the sender's files.
    let first = world
        .send(
            "alice",
            "bob",
            "Lunch on Friday",
            "Shall we meet at noon?",
            "",
        )
        .unwrap();
    assert_eq!(first.state, sent::SENT);
    assert_eq!(first.id.len(), 32);
    assert_eq!(
        world.notices.iter().cloned().collect::<Vec<_>>(),
        [("bob".to_string(), "alice".to_string())]
    );
    assert_eq!(
        world.files.keys().cloned().collect::<Vec<_>>(),
        [("alice".to_string(), "to/bob/0".to_string())]
    );
    assert_eq!(
        world
            .log
            .iter()
            .filter(|l| l.starts_with("tx") || l.starts_with("write") || l.starts_with("remove"))
            .collect::<Vec<_>>(),
        ["tx alice: notify", "write alice to/bob/0"],
        "the notice, then the file, and nothing else"
    );
    let stored = world.files[&("alice".to_string(), "to/bob/0".to_string())].clone();
    assert_eq!(psio::from_pssz::<Outbox>(&stored).unwrap().letters.len(), 1);
    for text in ["Lunch", "noon", "alice", "bob"] {
        assert!(
            !stored.windows(text.len()).any(|w| w == text.as_bytes()),
            "{text:?} is readable in the stored file"
        );
    }

    // THE SECOND LETTER to the same account: the notice is there, so the file is all that is written.
    world.log.clear();
    let second = world
        .send("alice", "bob", "PS", "Bring the map.", "")
        .unwrap();
    assert_ne!(second.id, first.id);
    assert_eq!(world.count("tx"), 0, "no second notice");
    assert_eq!(world.count("write"), 1);
    assert_eq!(world.notices.len(), 1);
    assert_eq!(world.files.len(), 1);

    // BOB'S INBOX: both, the newest first, unread, opened in ONE ask of his vault, and nothing signed.
    world.log.clear();
    let inbox = world.inbox("bob");
    assert_eq!(inbox.unopened, 0);
    assert_eq!(inbox.letters.len(), 2);
    let lunch = inbox.letters.iter().find(|m| m.id == first.id).unwrap();
    assert_eq!(
        (
            lunch.from.as_str(),
            lunch.to.as_str(),
            lunch.subject.as_str(),
            world.text("bob", &first.id).as_deref()
        ),
        (
            "alice",
            "bob",
            "Lunch on Friday",
            Some("Shall we meet at noon?")
        )
    );
    assert_eq!(lunch.first_line, "Shall we meet at noon?");
    assert!(lunch.unread && lunch.in_reply_to.is_empty() && lunch.time_ms > 0);
    assert_eq!((box_asks(&world, "bob"), store_asks(&world, "bob")), (1, 1));
    assert_eq!(
        world.count("tx") + world.count("write"),
        0,
        "reading signs and stores nothing"
    );

    // OPENING ONE is kept on the device and nowhere else.
    world.log.clear();
    world
        .call("bob", "mark_read", psio::to_pssz(&(first.id.clone(),)))
        .unwrap();
    assert_eq!(
        world.count("tx") + world.count("write") + world.count("query"),
        0
    );
    let inbox = world.inbox("bob");
    let unread: Vec<bool> = [&first.id, &second.id]
        .iter()
        .map(|id| inbox.letters.iter().find(|m| &m.id == *id).unwrap().unread)
        .collect();
    assert_eq!(unread, [false, true]);
    assert!(world
        .call("bob", "mark_read", psio::to_pssz(&("zz".to_string(),)))
        .is_err());

    // CAROL, a third account: her inbox has nothing, and alice's file for bob opens for none of her keys.
    let carols = world.inbox("carol");
    assert_eq!((carols.letters.len(), carols.unopened), (0, 0));
    world.notices.insert(("carol".into(), "alice".into()));
    world
        .files
        .insert(("alice".into(), "to/carol/0".into()), stored.clone());
    let carols = world.inbox("carol");
    assert_eq!(
        carols.letters.len(),
        0,
        "a letter for somebody else is not opened"
    );
    assert_eq!(carols.unopened, 1);
    world
        .notices
        .remove(&("carol".to_string(), "alice".to_string()));
    world
        .files
        .remove(&("alice".to_string(), "to/carol/0".to_string()));

    // BOB REPLIES: his own notice and his own file, and the letter says what it answers.
    world.log.clear();
    let reply = world
        .send(
            "bob",
            "alice",
            "Re: Lunch on Friday",
            "Noon is good.",
            &first.id,
        )
        .unwrap();
    assert_eq!(reply.state, sent::SENT);
    assert_eq!(
        world
            .log
            .iter()
            .filter(|l| l.starts_with("tx") || l.starts_with("write") || l.starts_with("remove"))
            .collect::<Vec<_>>(),
        ["tx bob: notify", "write bob to/alice/0"]
    );
    let alices = world.inbox("alice");
    assert_eq!(alices.letters.len(), 1);
    let answer = &alices.letters[0];
    assert_eq!(
        (
            answer.from.as_str(),
            answer.subject.as_str(),
            world.text("alice", &answer.id).as_deref()
        ),
        ("bob", "Re: Lunch on Friday", Some("Noon is good."))
    );
    assert_eq!(
        answer.in_reply_to, first.id,
        "a reply names the letter it answers"
    );

    // SENT: each account's own letters, from its own copy, opened by its own vault.
    let alice_sent = world.sent("alice");
    assert_eq!(
        alice_sent
            .iter()
            .map(|m| m.subject.as_str())
            .collect::<Vec<_>>()
            .len(),
        2
    );
    assert!(alice_sent
        .iter()
        .all(|m| m.from == "alice" && m.to == "bob" && !m.unread));
    assert!(alice_sent.iter().any(|m| m.id == first.id));
    assert_eq!(
        world.text("alice", &first.id).as_deref(),
        Some("Shall we meet at noon?")
    );
    let bob_sent = world.sent("bob");
    assert_eq!(bob_sent.len(), 1);
    assert_eq!(bob_sent[0].in_reply_to, first.id);
    assert!(world.sent("carol").is_empty());
}

#[test]
fn a_forged_letter_is_not_shown() {
    let mut world = World::with(&["alice", "bob", "carol"]);
    world.send("carol", "bob", "Hi", "from carol", "").unwrap();
    // Carol's file for bob is put where alice's would be: sealed to bob, but it says it is from carol.
    let carols = world.files[&("carol".to_string(), "to/bob/0".to_string())].clone();
    world
        .files
        .insert(("alice".into(), "to/bob/0".into()), carols);
    world.notices.insert(("bob".into(), "alice".into()));
    let inbox = world.inbox("bob");
    assert_eq!(
        inbox
            .letters
            .iter()
            .map(|m| m.from.as_str())
            .collect::<Vec<_>>(),
        ["carol"],
        "shown once, as carol's, from carol's own files"
    );
    assert_eq!(
        inbox.unopened, 1,
        "the copy in alice's files is not alice's letter"
    );
    // A file that is not an outbox, and a notice with no file under it.
    world
        .files
        .insert(("alice".into(), "to/bob/0".into()), b"junk".to_vec());
    assert_eq!(world.inbox("bob").unopened, 1);
    world
        .files
        .remove(&("alice".to_string(), "to/bob/0".to_string()));
    let inbox = world.inbox("bob");
    assert_eq!((inbox.letters.len(), inbox.unopened), (1, 0));
}

#[test]
fn nothing_is_sent_to_an_account_that_cannot_be_sealed_to() {
    let mut world = World::with(&["alice", "bob"]);
    world.keyless.insert("dave".into());
    world.changed.insert("bob".into());
    for (to, state) in [
        ("dave", sent::NO_KEY),
        ("nobody", sent::NO_ACCOUNT),
        ("bob", sent::KEY_CHANGED),
    ] {
        let answer = world.send("alice", to, "s", "b", "").unwrap();
        assert_eq!((answer.state, answer.id.as_str()), (state, ""), "{to}");
    }
    assert!(world
        .send("alice", "alice", "s", "b", "")
        .unwrap_err()
        .contains("somebody else"));
    assert!(world
        .send("alice", "bob", "", "", "")
        .unwrap_err()
        .contains("empty"));
    assert!(world.notices.is_empty() && world.files.is_empty());
    assert_eq!(world.count("tx") + world.count("write"), 0);

    // THE FILE FAILS after the notice: the letter is not stored, and the next send writes no second notice.
    world.changed.clear();
    world.fail_write = Some("declined: you did not let mail keep files for you".into());
    assert!(world.send("alice", "bob", "s", "b", "").is_err());
    assert_eq!((world.notices.len(), world.files.len()), (1, 0));
    assert_eq!(
        world.inbox("bob").letters.len(),
        0,
        "a notice with nothing under it shows nothing"
    );
    world.log.clear();
    world.send("alice", "bob", "s", "b", "").unwrap();
    assert_eq!(world.count("tx"), 0);
    assert_eq!(world.inbox("bob").letters.len(), 1, "stored once");
}

#[test]
fn only_mails_own_page_reads_or_sends() {
    assert!(may_call("mail", "mail/view", "mail"));
    for (origin, sender) in [
        ("mail", "mail"),
        ("chat", "chat/view"),
        ("chat", "chat"),
        ("home", "home/view"),
        ("chat", "mail/view"),
        ("mail", "chat/view"),
        ("", ""),
    ] {
        assert!(!may_call(origin, sender, "mail"), "{origin} {sender}");
    }
    let mut world = World::with(&["alice", "bob"]);
    world.send("alice", "bob", "s", "b", "").unwrap();
    world.log.clear();
    let send = psio::to_pssz(&(
        "bob".to_string(),
        "s".to_string(),
        "b".to_string(),
        String::new(),
    ));
    for (from, origin) in [
        ("chat/view", "chat"),
        ("chat", "chat"),
        ("mail", "mail"),
        ("home/view", "home"),
    ] {
        for (user, method, body) in [
            ("bob", "check", psio::to_pssz(&())),
            ("alice", "live", psio::to_pssz(&(Vec::<u8>::new(),))),
            ("alice", "send", send.clone()),
            ("bob", "mark_read", psio::to_pssz(&("ab".repeat(16),))),
        ] {
            assert!(
                world
                    .call_from(user, from, origin, method, body)
                    .unwrap_err()
                    .contains("own page only"),
                "{method} by {from} from {origin}"
            );
        }
    }
    assert!(
        world.log.is_empty(),
        "nothing was asked of anybody for them: {:?}",
        world.log
    );
    // THE PLUGIN HAS NO CALL THAT ANSWERS A FOLDER: a view has its letters by a live query and no other way.
    for method in ["inbox", "sent"] {
        assert!(
            world.call("bob", method, psio::to_pssz(&())).is_err(),
            "{method}"
        );
    }
    assert!(
        world.log.is_empty(),
        "nothing was read for them: {:?}",
        world.log
    );
    // Nobody signed in.
    assert!(world
        .call("", "check", psio::to_pssz(&()))
        .unwrap_err()
        .contains("sign in"));
}

#[test]
fn the_plugin_packs_what_the_service_unpacks_and_reads_what_it_answers() {
    let notify: mail::action_structs::notify =
        psio::from_pssz(&notify_action("bob").unwrap()).unwrap();
    assert_eq!(notify.to, "bob".parse::<psibase::AccountNumber>().unwrap());
    assert!(notify_action("").is_err() && notify_action("Bob").is_err());

    let page =
        r#"{"data":{"notices":{"from":["alice","carol"],"hasNextPage":true,"endCursor":"carol"}}}"#;
    assert_eq!(
        read_notices(page).unwrap(),
        (
            vec!["alice".to_string(), "carol".to_string()],
            Some("carol".to_string())
        )
    );
    let last = r#"{"data":{"notices":{"from":[],"hasNextPage":false,"endCursor":""}}}"#;
    assert_eq!(read_notices(last).unwrap(), (vec![], None));
    for bad in [
        r#"{"data":{"notices":{"from":["Not A Name"],"hasNextPage":false,"endCursor":""}}}"#,
        r#"{"data":{"notices":{"from":["alice"]}}}"#,
        r#"{"data":{"notices":null}}"#,
        r#"{"errors":[{"message":"no"}]}"#,
        "not json",
    ] {
        assert!(read_notices(bad).is_err(), "{bad}");
    }
    assert!(read_noticed(r#"{"data":{"noticed":true}}"#).unwrap());
    assert!(!read_noticed(r#"{"data":{"noticed":false}}"#).unwrap());
    assert!(read_noticed(r#"{"data":{}}"#).is_err());
    assert_eq!(api::outbox_path("bob").as_deref(), Some("to/bob"));
    assert_eq!(APP, api::SERVICE);
}
