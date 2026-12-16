//! A letter between two people with real keys: sealed by the code that
//! seals it on a network, opened by each one's played vault.

mod common;

use common::{number, Person, APP, CHAIN};
use mail_client_plugin::api::{
    Letter, Outbox, Sealed, ID_LEN, LETTER, MAX_BODY, MAX_OUTBOX, MAX_SUBJECT, OWN_COPY, OWN_KEY,
};
use mail_client_plugin::letters;
use psibase_client_plugin::host::{AppKey, DecapItem};

fn letter(from: &str, to: &str, subject: &str, body: &str) -> Letter {
    Letter {
        id: vec![0xab; ID_LEN],
        from: from.into(),
        to: to.into(),
        subject: subject.into(),
        body: body.into(),
        time_ms: 1_700_000_000_000,
        in_reply_to: None,
    }
}

fn sealed(letter: &Letter, from: &Person, to: &Person) -> Sealed {
    letters::seal(
        letter,
        &CHAIN,
        APP,
        &to.receiver_key(),
        &from.own_key(OWN_KEY),
        &[11u8; 32],
        &[12u8; 32],
    )
    .unwrap()
}

/// What `who`'s vault makes of a box under `key`, as a letter of the kind `context`.
fn opened(who: &Person, key: AppKey, context: &[u8], sealed: &[u8]) -> Option<Letter> {
    let (eph, boxed) = letters::split(sealed)?;
    let secret = who
        .decap(
            &key,
            &[DecapItem {
                eph: eph.to_vec(),
                context: context.to_vec(),
            }],
        )
        .pop()?;
    letters::open(&secret, context, boxed)
}

#[test]
fn a_letter_is_sealed_to_the_receiver_and_to_the_sender_and_to_nobody_else() {
    let (alice, bob, carol) = (
        Person::new("alice"),
        Person::new("bob"),
        Person::new("carol"),
    );
    let written = letter(
        "alice",
        "bob",
        "Lunch on Friday",
        "Shall we meet at noon?\nBring the map.",
    );
    let both = sealed(&written, &alice, &bob);

    // The receiver's vault opens its box, with the key senders seal to before it ever opened Mail.
    assert_eq!(
        opened(&bob, AppKey::first_contact(), LETTER, &both.to_box),
        Some(written.clone())
    );
    // The sender's own vault opens the sender's copy, and not the receiver's box.
    assert_eq!(
        opened(&alice, AppKey::plain(OWN_KEY), OWN_COPY, &both.own_box),
        Some(written.clone())
    );
    assert_eq!(
        opened(&alice, AppKey::first_contact(), LETTER, &both.to_box),
        None
    );
    assert_eq!(
        opened(&alice, AppKey::plain(OWN_KEY), LETTER, &both.to_box),
        None
    );
    // The receiver does not open the sender's copy.
    for key in [AppKey::first_contact(), AppKey::plain(OWN_KEY)] {
        assert_eq!(opened(&bob, key, OWN_COPY, &both.own_box), None);
    }
    // A THIRD ACCOUNT opens neither, with either of its keys, as either kind.
    for key in [AppKey::first_contact(), AppKey::plain(OWN_KEY)] {
        for context in [LETTER, OWN_COPY] {
            for sealed in [&both.to_box, &both.own_box] {
                assert_eq!(opened(&carol, key.clone(), context, sealed), None);
            }
        }
    }
    // One kind of box does not open as the other, for its own receiver either.
    assert_eq!(
        opened(&bob, AppKey::first_contact(), OWN_COPY, &both.to_box),
        None
    );
    // A box that was changed opens for nobody.
    let mut changed = both.to_box.clone();
    *changed.last_mut().unwrap() ^= 1;
    assert_eq!(
        opened(&bob, AppKey::first_contact(), LETTER, &changed),
        None
    );

    // WHAT IS STORED is not readable text: nothing the person typed, and no name, is in the bytes.
    let stored = letters::added(None, both).unwrap();
    for text in ["Lunch", "Friday", "noon", "map", "alice", "bob"] {
        assert!(
            !stored
                .windows(text.len())
                .any(|window| window.eq_ignore_ascii_case(text.as_bytes())),
            "{text:?} is readable in what is stored"
        );
    }
}

#[test]
fn a_box_is_bound_to_the_network_the_account_and_the_app() {
    let (alice, bob) = (Person::new("alice"), Person::new("bob"));
    let written = letter("alice", "bob", "s", "b");
    let seal_with = |chain: &[u8; 32], app: &str| {
        letters::seal(
            &written,
            chain,
            app,
            &bob.receiver_key(),
            &alice.own_key(OWN_KEY),
            &[11u8; 32],
            &[12u8; 32],
        )
        .unwrap()
    };
    assert!(opened(
        &bob,
        AppKey::first_contact(),
        LETTER,
        &seal_with(&CHAIN, APP).to_box
    )
    .is_some());
    // Sealed as for another network, or as another app's: bob's vault here makes nothing of it.
    assert_eq!(
        opened(
            &bob,
            AppKey::first_contact(),
            LETTER,
            &seal_with(&[8u8; 32], APP).to_box
        ),
        None
    );
    assert_eq!(
        opened(
            &bob,
            AppKey::first_contact(),
            LETTER,
            &seal_with(&CHAIN, "chat").to_box
        ),
        None
    );
    // The two boxes of one letter never share a one-time key.
    assert!(letters::seal(
        &written,
        &CHAIN,
        APP,
        &bob.receiver_key(),
        &alice.own_key(OWN_KEY),
        &[11u8; 32],
        &[11u8; 32]
    )
    .is_err());
    assert_ne!(number("alice"), number("bob"));
}

#[test]
fn only_where_a_letter_was_stored_says_who_wrote_it() {
    let honest = letter("alice", "bob", "s", "b");
    assert!(letters::is_for(&honest, "alice", "bob"));
    // Found in carol's files, saying it is from alice: not alice's.
    assert!(!letters::is_for(&honest, "carol", "bob"));
    // Found in alice's file for bob, addressed to somebody else.
    assert!(!letters::is_for(&honest, "alice", "carol"));
    // An id, and an answered id, are 16 bytes.
    assert!(!letters::is_for(
        &Letter {
            id: vec![1; 15],
            ..honest.clone()
        },
        "alice",
        "bob"
    ));
    assert!(!letters::is_for(
        &Letter {
            in_reply_to: Some(vec![1; 3]),
            ..honest.clone()
        },
        "alice",
        "bob"
    ));
    assert!(letters::is_for(
        &Letter {
            in_reply_to: Some(vec![1; ID_LEN]),
            ..honest
        },
        "alice",
        "bob"
    ));
}

#[test]
fn the_outbox_file_grows_by_one_letter_and_is_never_written_over_blind() {
    let (alice, bob) = (Person::new("alice"), Person::new("bob"));
    let first = sealed(&letter("alice", "bob", "one", "1"), &alice, &bob);
    let second = sealed(&letter("alice", "bob", "two", "2"), &alice, &bob);
    let file = letters::added(None, first.clone()).unwrap();
    assert_eq!(
        psio::from_pssz::<Outbox>(&file).unwrap().letters,
        vec![first.clone()]
    );
    let file = letters::added(Some(&file), second.clone()).unwrap();
    assert_eq!(
        psio::from_pssz::<Outbox>(&file).unwrap().letters,
        vec![first, second.clone()],
        "the oldest first, and what was there is kept"
    );
    // A file that is not an outbox: nothing is made to write over it.
    assert!(letters::added(Some(b"not an outbox"), second.clone()).is_err());

    // Past the bound the OLDEST go, and the new letter is always in.
    let big = |n: u8| Sealed {
        to_box: vec![n; 300_000],
        own_box: vec![n; 300_000],
    };
    let mut file = letters::added(None, big(1)).unwrap();
    file = letters::added(Some(&file), big(2)).unwrap();
    assert!(file.len() <= MAX_OUTBOX);
    let kept = psio::from_pssz::<Outbox>(&file).unwrap().letters;
    assert_eq!(kept, vec![big(2)]);
    let file =
        letters::added(Some(&letters::added(None, big(1)).unwrap()), second.clone()).unwrap();
    assert!(file.len() <= MAX_OUTBOX);
    assert_eq!(
        psio::from_pssz::<Outbox>(&file).unwrap().letters,
        vec![big(1), second]
    );
    // One letter that does not fit by itself is not stored at all.
    let huge = Sealed {
        to_box: vec![1; MAX_OUTBOX],
        own_box: vec![1; 64],
    };
    assert!(letters::added(None, huge).is_err());
}

#[test]
fn what_was_typed_is_checked_in_words() {
    let ok = |to: &str, subject: &str, body: &str, reply: &str| {
        letters::checked("alice", to, subject, body, reply)
    };
    assert_eq!(ok("bob", "Hello", "text", ""), Ok(None));
    assert_eq!(ok("bob", "", "text", ""), Ok(None));
    assert_eq!(ok("bob", "Hello", "", ""), Ok(None));
    assert_eq!(
        ok("bob", "Re: Hello", "text", &"ab".repeat(ID_LEN)),
        Ok(Some(vec![0xab; ID_LEN]))
    );
    assert!(ok("", "s", "b", "")
        .unwrap_err()
        .contains("who the letter is for"));
    assert!(ok("Bob Smith", "s", "b", "")
        .unwrap_err()
        .contains("not a name"));
    assert!(ok("alice", "s", "b", "")
        .unwrap_err()
        .contains("somebody else"));
    assert!(ok("bob", " ", "\n ", "").unwrap_err().contains("empty"));
    assert!(ok("bob", &"s".repeat(MAX_SUBJECT + 1), "b", "")
        .unwrap_err()
        .contains("subject"));
    assert!(ok("bob", &"s".repeat(MAX_SUBJECT), "b", "").is_ok());
    assert!(ok("bob", "two\nlines", "b", "")
        .unwrap_err()
        .contains("one line"));
    assert!(ok("bob", "s", &"b".repeat(MAX_BODY + 1), "")
        .unwrap_err()
        .contains("too long"));
    assert!(ok("bob", "s", &"b".repeat(MAX_BODY), "").is_ok());
    for bad in ["abc", "zz", &"ab".repeat(ID_LEN - 1)] {
        assert!(ok("bob", "s", "b", bad)
            .unwrap_err()
            .contains("not a letter"));
    }
    // No word of the plumbing is said to the person.
    for why in [
        ok("", "s", "b", ""),
        ok("Bob Smith", "s", "b", ""),
        ok("alice", "s", "b", ""),
        ok("bob", "", "", ""),
        ok("bob", "s", "b", "zz"),
    ] {
        let why = why.unwrap_err().to_lowercase();
        for word in [
            "pssz",
            "cid",
            "ipfs",
            "transaction",
            "hex",
            "byte",
            "account",
        ] {
            assert!(!why.contains(word), "{why}");
        }
    }
}

#[test]
fn a_list_shows_how_a_letter_begins_and_the_newest_first() {
    assert_eq!(letters::first_line("\n\n  Dear Bob,  \nmore"), "Dear Bob,");
    assert_eq!(letters::first_line(""), "");
    let long = "é".repeat(letters::FIRST_LINE + 50);
    let short = letters::first_line(&long);
    assert_eq!(short.chars().count(), letters::FIRST_LINE);
    assert!(short.ends_with('…'));
    assert_eq!(
        letters::first_line(&"x".repeat(letters::FIRST_LINE))
            .chars()
            .count(),
        letters::FIRST_LINE
    );

    assert_eq!(letters::reply_subject("Lunch"), "Re: Lunch");
    assert_eq!(letters::reply_subject("Re: Lunch"), "Re: Lunch");
    assert_eq!(letters::reply_subject("RE: Lunch"), "RE: Lunch");
    assert_eq!(letters::reply_subject("é"), "Re: é");

    let at = |id: u8, time_ms: u64| {
        letters::message(
            &Letter {
                id: vec![id; ID_LEN],
                time_ms,
                ..letter("alice", "bob", "s", "b")
            },
            true,
        )
    };
    let order: Vec<u64> = letters::newest_first(vec![at(1, 10), at(2, 30), at(3, 20)])
        .iter()
        .map(|m| m.time_ms)
        .collect();
    assert_eq!(order, [30, 20, 10]);
    let shown = letters::message(
        &Letter {
            in_reply_to: Some(vec![0xcd; ID_LEN]),
            ..letter("alice", "bob", "Subject", "\nFirst\nSecond")
        },
        true,
    );
    assert_eq!(
        (
            shown.id.as_str(),
            shown.first_line.as_str(),
            shown.in_reply_to.as_str(),
            shown.unread
        ),
        (
            "ab".repeat(ID_LEN).as_str(),
            "First",
            "cd".repeat(ID_LEN).as_str(),
            true
        )
    );
    assert_eq!(
        shown.body, "\nFirst\nSecond",
        "the whole text is kept as it was written"
    );
}
