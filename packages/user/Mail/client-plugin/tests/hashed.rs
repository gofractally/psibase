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
        assert_eq!(found.body, "From a long way off.");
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
            .remove(&(says.to_string(), "to/bob".to_string()))
            .unwrap();
        world
            .files
            .insert((stored_in.to_string(), "to/bob".to_string()), file);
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
        body: message.body.clone(),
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
