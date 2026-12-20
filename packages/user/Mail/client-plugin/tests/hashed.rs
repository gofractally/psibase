//! Mail between accounts whose NAME does not fit their number (hashed
//! accounts), over the played world (`common`).
//!
//! Mail's query service says a sender by the text of its number, which for
//! a hashed account is `#` and 13 characters; a letter says its sender and
//! its receiver by name. The two are one account, and are held to be one
//! by their numbers (`psibase_client_plugin::names`).

mod common;

use common::World;
use mail_client_plugin::api::sent;
use mail_client_plugin::{letters, read_notices};
use psibase_client_plugin::names::AccountNumber;

/// A name that does not fit its number, and what its number reads as.
const HASHED: &str = "tkbznonku";
const HASHED_NUMBER: &str = "#lahl5g6q6hxia";
/// A name of the same length that is read back from its number.
const READABLE: &str = "tkaghnhqw";

#[test]
fn the_two_names_are_of_the_two_kinds() {
    let hashed = AccountNumber::from_text(HASHED).unwrap();
    assert!(hashed.is_hashed());
    assert_eq!(hashed.text(), HASHED_NUMBER);
    assert_eq!(AccountNumber::from_text(HASHED_NUMBER), Some(hashed));
    let readable = AccountNumber::from_text(READABLE).unwrap();
    assert!(!readable.is_hashed());
    assert_eq!(readable.text(), READABLE);
}

#[test]
fn a_letter_from_a_hashed_account_is_in_the_inbox_under_its_name() {
    for receiver in [READABLE, "bob"] {
        let mut world = World::with(&[HASHED, READABLE, "bob"]);
        let letter = world
            .send(HASHED, receiver, "Hello", "From a long way off.", "")
            .unwrap();
        assert_eq!(letter.state, sent::SENT);
        let inbox = world.inbox(receiver);
        assert_eq!(inbox.unopened, 0, "to {receiver}");
        assert_eq!(inbox.letters.len(), 1, "to {receiver}");
        let found = &inbox.letters[0];
        assert_eq!(
            (found.id.as_str(), found.from.as_str(), found.to.as_str()),
            (letter.id.as_str(), HASHED, receiver),
            "a person reads the sender's name, not its number"
        );
        assert_eq!(
            world.text(receiver, &found.id).as_deref(),
            Some("From a long way off.")
        );
    }
}

#[test]
fn a_page_of_notices_names_a_hashed_sender_by_its_number() {
    let page = format!(
        r#"{{"data":{{"notices":{{"from":["alice","{HASHED_NUMBER}"],"hasNextPage":true,"endCursor":"{HASHED_NUMBER}"}}}}}}"#
    );
    assert_eq!(
        read_notices(&page).unwrap(),
        (
            vec!["alice".to_string(), HASHED_NUMBER.to_string()],
            Some(HASHED_NUMBER.to_string())
        )
    );
    // What is no account's text is still refused, in either place.
    for bad in [
        r##"{"data":{"notices":{"from":["#"],"hasNextPage":false,"endCursor":""}}}"##,
        r##"{"data":{"notices":{"from":["Not A Name"],"hasNextPage":false,"endCursor":""}}}"##,
        r##"{"data":{"notices":{"from":[""],"hasNextPage":false,"endCursor":""}}}"##,
        r##"{"data":{"notices":{"from":["alice+1"],"hasNextPage":false,"endCursor":""}}}"##,
        r##"{"data":{"notices":{"from":[],"hasNextPage":true,"endCursor":"#"}}}"##,
    ] {
        assert!(read_notices(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_letter_in_one_accounts_files_that_says_another_wrote_it_is_refused() {
    // In the HASHED account's files, a letter that says the readable one wrote it; and the other way round.
    for (stored_in, says) in [(HASHED, READABLE), (READABLE, HASHED)] {
        let mut world = World::with(&[HASHED, READABLE, "bob"]);
        world.send(says, "bob", "Hi", "as myself", "").unwrap();
        let file = world
            .files
            .remove(&(says.to_string(), "to/bob/0".to_string()))
            .unwrap();
        world
            .files
            .insert((stored_in.to_string(), "to/bob/0".to_string()), file);
        world.notices.clear();
        world
            .notices
            .insert(("bob".to_string(), stored_in.to_string()));
        let inbox = world.inbox("bob");
        assert_eq!(
            (inbox.letters.len(), inbox.unopened),
            (0, 1),
            "in {stored_in}'s files, saying {says}"
        );
    }
}

#[test]
fn where_a_letter_was_found_is_said_by_name_or_by_number() {
    let mut world = World::with(&[HASHED, READABLE]);
    world.send(HASHED, READABLE, "Hi", "one", "").unwrap();
    let inbox = world.inbox(READABLE);
    let message = &inbox.letters[0];
    let letter = mail_client_plugin::api::Letter {
        id: letters::unhex(&message.id).unwrap(),
        from: message.from.clone(),
        to: message.to.clone(),
        subject: message.subject.clone(),
        body: world.text(READABLE, &message.id).unwrap(),
        time_ms: message.time_ms,
        in_reply_to: None,
    };
    // The account it was found at, as the service says it and as its name: one account.
    assert!(letters::is_for(&letter, HASHED_NUMBER, READABLE));
    assert!(letters::is_for(&letter, HASHED, READABLE));
    // Another account, either way round, in either place.
    assert!(!letters::is_for(&letter, READABLE, READABLE));
    assert!(!letters::is_for(&letter, HASHED_NUMBER, HASHED));
    assert!(!letters::is_for(&letter, HASHED_NUMBER, HASHED_NUMBER));
    // The receiver said by its number, where the letter says its name.
    let back = mail_client_plugin::api::Letter {
        from: READABLE.to_string(),
        to: HASHED.to_string(),
        ..letter.clone()
    };
    assert!(letters::is_for(&back, READABLE, HASHED_NUMBER));
    assert!(!letters::is_for(&back, READABLE, "bob"));
    // What is no account's text is nobody's.
    let nobody = mail_client_plugin::api::Letter {
        from: "Not A Name".to_string(),
        ..letter.clone()
    };
    assert!(!letters::is_for(&nobody, "Not A Name", READABLE));
}

#[test]
fn a_hashed_account_gets_a_letter_addressed_by_its_name() {
    for sender in [READABLE, "bob"] {
        let mut world = World::with(&[HASHED, READABLE, "bob"]);
        let letter = world.send(sender, HASHED, "Hello", "To you.", "").unwrap();
        assert_eq!(letter.state, sent::SENT);
        let inbox = world.inbox(HASHED);
        assert_eq!(
            (inbox.letters.len(), inbox.unopened),
            (1, 0),
            "from {sender}"
        );
        assert_eq!(
            (inbox.letters[0].from.as_str(), inbox.letters[0].to.as_str()),
            (sender, HASHED)
        );
        // And the sender's own copy of it.
        let own = world.sent(sender);
        assert_eq!(own.len(), 1);
        assert_eq!((own[0].from.as_str(), own[0].to.as_str()), (sender, HASHED));
    }
}

#[test]
fn two_hashed_accounts_write_to_each_other() {
    // (A second name that does not fit its number: any name longer than 12 characters is hashed.)
    let other = "a-long-name-of-somebody1";
    assert!(AccountNumber::from_text(other).unwrap().is_hashed());
    let mut world = World::with(&[HASHED, other]);
    world.send(HASHED, other, "One", "there", "").unwrap();
    world.send(other, HASHED, "Two", "and back", "").unwrap();
    let there = world.inbox(other);
    assert_eq!((there.letters.len(), there.unopened), (1, 0));
    assert_eq!(there.letters[0].from, HASHED);
    let back = world.inbox(HASHED);
    assert_eq!((back.letters.len(), back.unopened), (1, 0));
    assert_eq!(back.letters[0].from, other);
}

/// The file of the hashed account's letters in a sender's files.
const HASHED_FOLDER: &str = "to/#lahl5g6q6hxia";
/// The first part of the letters for the hashed account.
const HASHED_FILE: &str = "to/#lahl5g6q6hxia/0";

/// The files of `account` in this world, by their paths.
fn files_of(world: &World, account: &str) -> Vec<String> {
    world
        .files
        .keys()
        .filter(|(owner, _)| owner == account)
        .map(|(_, path)| path.clone())
        .collect()
}

#[test]
fn a_letter_is_found_however_the_host_writes_its_receiver() {
    // THE RECEIVER IS ONE ACCOUNT under its name and under the text of its number: the host signs it in
    // under either. (A sender types its name: `send` takes no `#` text.)
    for signed_in in [HASHED, HASHED_NUMBER] {
        let mut world = World::with(&[HASHED, "bob"]);
        let letter = world.send("bob", HASHED, "Hello", "To you.", "").unwrap();
        assert_eq!(letter.state, sent::SENT);
        // ONE FILE, named from the account's number.
        assert_eq!(files_of(&world, "bob"), [HASHED_FILE]);
        let inbox = world.inbox(signed_in);
        assert_eq!(
            (inbox.letters.len(), inbox.unopened),
            (1, 0),
            "signed in as {signed_in}"
        );
        assert_eq!(
            (inbox.letters[0].id.as_str(), inbox.letters[0].from.as_str()),
            (letter.id.as_str(), "bob")
        );
    }
}

#[test]
fn the_letters_sent_are_listed_once_and_a_file_that_is_no_accounts_is_not_read() {
    let mut world = World::with(&[HASHED, "bob"]);
    let one = world.send("bob", HASHED, "One", "the first", "").unwrap();
    let two = world.send("bob", HASHED, "Two", "the second", "").unwrap();
    assert_eq!((one.state, two.state), (sent::SENT, sent::SENT));
    assert_eq!(files_of(&world, "bob"), [HASHED_FILE]);
    let listed = |world: &mut World| -> Vec<(String, String, String)> {
        let mut all: Vec<(String, String, String)> = world
            .sent("bob")
            .into_iter()
            .map(|letter| (letter.subject, letter.id, letter.to))
            .collect();
        all.sort();
        all
    };
    let both = vec![
        ("One".to_string(), one.id.clone(), HASHED.to_string()),
        ("Two".to_string(), two.id.clone(), HASHED.to_string()),
    ];
    assert_eq!(listed(&mut world), both);
    // A FILE UNDER THE ACCOUNT'S NAME, or under any text that is not the one its number gives, is no
    // account's file: its letters are
    // not listed a second time, and the receiver is not shown them twice under either text.
    let file = world.files[&("bob".to_string(), HASHED_FILE.to_string())].clone();
    for no_accounts in [HASHED, "_lahl5g6q6hxia"] {
        world.files.insert(
            ("bob".to_string(), format!("to/{no_accounts}/0")),
            file.clone(),
        );
    }
    world.log.clear();
    assert_eq!(listed(&mut world), both);
    // (NOT READ: nothing under either of those names was listed or fetched. And the two letters of the
    // account's own folder are on the device since they were stored: the vault is asked about no box.)
    for no_accounts in [HASHED, "_lahl5g6q6hxia"] {
        let touched: Vec<&String> = world
            .log
            .iter()
            .filter(|line| line.starts_with("files") && line.contains(&format!("to/{no_accounts}")))
            .collect();
        assert!(touched.is_empty(), "{touched:?}");
    }
    assert_eq!(common::pen::box_asks(&world, "bob"), 0, "{:?}", world.log);
    for signed_in in [HASHED, HASHED_NUMBER] {
        assert_eq!(world.inbox(signed_in).letters.len(), 2, "{signed_in}");
    }
}

#[test]
fn a_reply_goes_to_the_file_the_first_letter_would() {
    let mut world = World::with(&[HASHED, "bob"]);
    world.send(HASHED, "bob", "First", "hello", "").unwrap();
    let got = world.inbox("bob").letters[0].clone();
    // bob answers whoever the letter says wrote it, and then writes to the account anew.
    let answer = world
        .send("bob", &got.from, "Re: First", "and back", &got.id)
        .unwrap();
    let anew = world.send("bob", HASHED, "Another", "again", "").unwrap();
    assert_eq!((answer.state, anew.state), (sent::SENT, sent::SENT));
    assert_eq!(files_of(&world, "bob"), [HASHED_FILE]);
    for signed_in in [HASHED, HASHED_NUMBER] {
        let inbox = world.inbox(signed_in);
        let mut subjects: Vec<&str> = inbox.letters.iter().map(|l| l.subject.as_str()).collect();
        subjects.sort();
        assert_eq!(subjects, ["Another", "Re: First"], "{signed_in}");
        let reply = inbox
            .letters
            .iter()
            .find(|l| l.subject == "Re: First")
            .unwrap();
        assert_eq!(reply.in_reply_to, got.id);
    }
}

#[test]
fn a_files_name_is_its_accounts_own_text_and_no_two_accounts_have_one_file() {
    use mail_client_plugin::api::{outbox_account, outbox_name, outbox_path};
    // THE ACCOUNT'S OWN TEXT, whichever way it is written: a readable account's name, and for a hashed
    // account `#` and its number's 13 characters.
    assert_eq!(outbox_name("bob").as_deref(), Some("bob"));
    assert_eq!(outbox_name(READABLE).as_deref(), Some(READABLE));
    assert_eq!(outbox_name(HASHED).as_deref(), Some(HASHED_NUMBER));
    assert_eq!(outbox_name(HASHED_NUMBER).as_deref(), Some(HASHED_NUMBER));
    assert_eq!(outbox_path(HASHED).as_deref(), Some(HASHED_FOLDER));
    assert_eq!(outbox_path(HASHED_NUMBER).as_deref(), Some(HASHED_FOLDER));
    // AN ACCOUNT NAMED AS THE HASHED ONE'S NUMBER READS (the 13 characters are a name too) is another
    // account, and its file is another file.
    let alike = "lahl5g6q6hxia";
    let (it, hashed) = (
        AccountNumber::from_text(alike).unwrap(),
        AccountNumber::from_text(HASHED).unwrap(),
    );
    assert_ne!(it, hashed);
    assert_ne!(outbox_name(alike), outbox_name(HASHED));
    // Every file's name gives its own account back, and no other account has that name.
    let all = [
        "bob",
        READABLE,
        HASHED,
        HASHED_NUMBER,
        alike,
        "a-long-name-of-somebody1",
        "a",
        "x-1",
    ];
    for account in all {
        let name = outbox_name(account).unwrap();
        assert_eq!(
            Some(name.clone()),
            AccountNumber::from_text(account).map(|number| number.text()),
            "{account}"
        );
        assert_eq!(outbox_account(&name), Some(name.clone()), "{account}");
        for other in all {
            assert_eq!(
                outbox_name(other) == Some(name.clone()),
                AccountNumber::from_text(other) == AccountNumber::from_text(account),
                "{account} and {other}"
            );
        }
    }
    // What is no primary account's text has no file.
    for none in ["", "Bob", "bob+1", "_bob", "#", "a/b", ".."] {
        assert_eq!(outbox_name(none), None, "{none:?}");
    }
    // A NAME THAT IS NOT THE TEXT ITS OWN NUMBER GIVES is no account's file: a hashed account's name,
    // and what is no account's text at all.
    for none in [
        HASHED,
        "a-long-name-of-somebody1",
        "_lahl5g6q6hxia",
        "_bob",
        "",
        "Bob",
        "bob+1",
    ] {
        assert_eq!(outbox_account(none), None, "{none:?}");
    }
    assert_eq!(
        outbox_account(HASHED_NUMBER).as_deref(),
        Some(HASHED_NUMBER)
    );
    assert_eq!(outbox_account("bob").as_deref(), Some("bob"));
}

// ---- an account is taken by its name or by its number's text, and compared by number ----

#[test]
fn who_a_letter_is_for_is_an_account_under_either_text_and_never_its_writer() {
    let checked = |user: &str, to: &str| letters::checked(user, to, "A subject", "A line.", "");
    // The receiver, by its name or by the text of its number.
    assert_eq!(checked("bob", HASHED), Ok(None));
    assert_eq!(checked("bob", HASHED_NUMBER), Ok(None));
    assert_eq!(checked(HASHED_NUMBER, "bob"), Ok(None));
    // A LETTER GOES TO SOMEBODY ELSE: the writer is the writer under either text.
    let own = Err("A letter goes to somebody else.".to_string());
    assert_eq!(checked(HASHED, HASHED), own);
    assert_eq!(checked(HASHED, HASHED_NUMBER), own);
    assert_eq!(checked(HASHED_NUMBER, HASHED), own);
    assert_eq!(checked("bob", "bob"), own);
    // What is no primary account's text is nobody.
    for nobody in [
        "Bob",
        "bob+1",
        "#",
        "#lahl5g6q6hxi",
        "two words",
        "_lahl5g6q6hxia",
    ] {
        assert_eq!(
            checked("bob", nobody),
            Err(format!("{nobody:?} is not a name on this network.")),
        );
    }
}

#[test]
fn the_notice_names_the_receiver_by_number_under_either_text() {
    let number = AccountNumber::from_text(HASHED).unwrap().value;
    assert_eq!(
        mail_client_plugin::notify_action(HASHED).unwrap(),
        psio::to_pssz(&(number,))
    );
    assert_eq!(
        mail_client_plugin::notify_action(HASHED_NUMBER).unwrap(),
        psio::to_pssz(&(number,))
    );
    for nobody in ["Bob", "bob+1", "#", ""] {
        assert!(
            mail_client_plugin::notify_action(nobody).is_err(),
            "{nobody:?}"
        );
    }
}

#[test]
fn an_account_the_host_writes_by_its_number_sends_and_its_own_copy_is_its_own() {
    let mut world = World::with(&[HASHED, "bob"]);
    // Signed in under the text of its number: the letter is sealed and stored all the same.
    let letter = world
        .send(HASHED_NUMBER, "bob", "Hi", "From a number.", "")
        .unwrap();
    assert_eq!(letter.state, sent::SENT);
    let inbox = world.inbox("bob");
    assert_eq!((inbox.letters.len(), inbox.unopened), (1, 0));
    // (The letter says its writer as the writer's host wrote it.)
    assert_eq!(
        (inbox.letters[0].id.as_str(), inbox.letters[0].from.as_str()),
        (letter.id.as_str(), HASHED_NUMBER)
    );
    assert_eq!(
        world.text("bob", &letter.id).as_deref(),
        Some("From a number.")
    );
    // ITS OWN COPY is the account's, under either text: the box is bound to the account's number.
    for signed_in in [HASHED_NUMBER, HASHED] {
        let own = world.sent(signed_in);
        assert_eq!(own.len(), 1, "{signed_in}");
        assert_eq!(
            (own[0].id.as_str(), own[0].to.as_str()),
            (letter.id.as_str(), "bob")
        );
    }
    // A NUMBERED ACCOUNT (`bob+1`) is no letter's account: nothing is sealed to one or from one.
    let (bob, writer) = (common::Person::new("bob"), common::Person::new(HASHED));
    let sealed = |from: &str, to: &str| {
        letters::seal(
            &mail_client_plugin::api::Letter {
                id: vec![1; 16],
                from: from.into(),
                to: to.into(),
                subject: "A subject".into(),
                body: "A line.".into(),
                time_ms: 1,
                in_reply_to: None,
            },
            &common::CHAIN,
            common::APP,
            &bob.receiver_key(),
            &writer.own_key(mail_client_plugin::api::OWN_KEY),
            &[21; 32],
            &[22; 32],
        )
        .map(|_| ())
    };
    assert_eq!(sealed(HASHED_NUMBER, "bob"), Ok(()));
    let none = Err("not an account's name".to_string());
    assert_eq!(sealed(HASHED_NUMBER, "bob+1"), none);
    assert_eq!(sealed("tkbznonku+1", "bob"), none);
}

/// WAITS FOR THE KEY DIRECTORY. Mail takes the receiver under either text,
/// and the key directory, asked for the receiver's key, takes a NAME only:
/// `"#lahl5g6q6hxia" is not an account name` is what the person reads.
#[test]
#[ignore = "waits for KeyRoots: key_of takes an account's name only (KeyRoots/client-plugin/api/src/lib.rs number_of, client-plugin/src/lib.rs account_query)"]
fn a_letter_to_an_account_typed_as_its_number_is_sent_and_found() {
    let mut world = World::with(&[HASHED, "bob"]);
    world
        .send(HASHED_NUMBER, "bob", "Hi", "From a number.", "")
        .unwrap();
    let got = world.inbox("bob").letters[0].clone();
    // bob answers whoever the letter says wrote it: the text of a number.
    let answer = world
        .send("bob", &got.from, "Re: Hi", "And back.", &got.id)
        .unwrap();
    assert_eq!(answer.state, sent::SENT);
    assert_eq!(files_of(&world, "bob"), [HASHED_FILE]);
    for signed_in in [HASHED, HASHED_NUMBER] {
        let inbox = world.inbox(signed_in);
        assert_eq!((inbox.letters.len(), inbox.unopened), (1, 0), "{signed_in}");
        assert_eq!(inbox.letters[0].in_reply_to, got.id);
    }
}
