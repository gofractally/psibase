//! What the terminal view says, as text, what each key does, and what an
//! answer of the plugin changes.
//!
//! THE PLUGIN'S ANSWERS ARE THE PLUGIN'S OWN BYTES: the files its tests
//! keep for the page (`ui/src/fixtures/`, written by
//! `client-plugin/tests/live.rs`: alice wrote "One" to bob in two lines,
//! one more letter there bob cannot open, read at 00:00 UTC of 1 January
//! 2024). The view's requests are compared with the requests kept there.

use mail_cli_view::{
    lines, press, queries, reading, sent_words, took_inbox, took_letter, when, Effect, Mode, Model,
    Row, NOT_LIVE, SEND, SUBJECT, TEXT, TO, UPDATED,
};
use mail_client_api::sent;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::term::Key;

/// The id the plugin's tests gave the letter "One".
const ONE: &str = "00001001010101010101010101010101";

fn kept(name: &str) -> Vec<u8> {
    let file = format!(
        "{}/../ui/src/fixtures/{name}.bin",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(&file).unwrap_or_else(|_| panic!("{file}"))
}

/// An answer as the plugin sends it: of no block, and not kept current.
fn says(answer: Vec<u8>) -> Result<Live, String> {
    Ok(Live {
        block: 0,
        pending: false,
        followed: false,
        answer,
    })
}

fn flat(m: &Model) -> String {
    lines(m).join("\n")
}

fn key(code: &str) -> Key {
    Key {
        code: code.into(),
        ..Key::default()
    }
}

fn letter(id: &str, from: &str, subject: &str, first_line: &str, unread: bool) -> Row {
    Row {
        id: id.into(),
        from: from.into(),
        subject: subject.into(),
        first_line: first_line.into(),
        time_ms: 2_000_000_000_000,
        unread,
    }
}

fn typed(m: &mut Model, text: &str) {
    for c in text.chars() {
        assert_eq!(press(m, &key(&c.to_string())), None);
    }
}

#[test]
fn a_time_is_said_as_a_day_and_a_minute() {
    assert_eq!(when(0), "1970-01-01 00:00");
    assert_eq!(when(2_000_000_000_000), "2033-05-18 03:33");
    assert_eq!(
        when(951_782_400_000 + 23 * 3_600_000 + 59 * 60_000),
        "2000-02-29 23:59"
    );
    // A LETTER'S TIME IS ITS WRITER'S WORD, any number at all: the greatest there is is said and breaks
    // nothing. (By hand: 18446744073709551 seconds are 25 minutes past 14 o'clock of their day.)
    let far = when(u64::MAX);
    assert!(far.ends_with(" 14:25"), "{far}");
}

#[test]
fn the_inbox_a_letter_and_the_empty_states() {
    assert!(flat(&Model::default()).contains("Checking…"));
    let empty = flat(&Model {
        letters: Some(vec![]),
        ..Model::default()
    });
    assert!(
        empty.contains("No letters yet. Press c to write one."),
        "{empty}"
    );

    let mut m = Model {
        letters: Some(vec![
            letter(
                "aa",
                "alice",
                "Lunch on Friday",
                "Shall we meet at noon?",
                true,
            ),
            letter("bb", "carol", "", "hello", false),
        ]),
        unopened: 2,
        ..Model::default()
    };
    let list = flat(&m);
    assert!(
        list.contains(
            ">* alice              2033-05-18 03:33  Lunch on Friday  Shall we meet at noon?"
        ),
        "{list}"
    );
    assert!(
        list.contains("   carol              2033-05-18 03:33  (no subject)  hello"),
        "{list}"
    );
    assert!(list.contains("2 could not be opened."));
    assert!(
        list.lines().all(|line| line.chars().count() <= 100),
        "{list}"
    );

    // Down, then up; not past either end.
    assert_eq!(press(&mut m, &key("Down")), None);
    assert_eq!(press(&mut m, &key("Down")), None);
    assert_eq!(m.chosen, 1);
    press(&mut m, &key("Up"));
    press(&mut m, &key("Up"));
    assert_eq!(m.chosen, 0);

    // OPENING an unread letter says so to the plugin; the view itself marks nothing.
    assert_eq!(reading(&m), None);
    assert_eq!(
        press(&mut m, &key("Enter")),
        Some(Effect::Opened("aa".into()))
    );
    assert_eq!(m.mode, Mode::Read);
    assert_eq!(reading(&m).as_deref(), Some("aa"));
    // Its text is what the plugin says of THAT letter: none before, and never another letter's.
    assert_eq!(
        flat(&m),
        "Mail: Lunch on Friday\nFrom alice   2033-05-18 03:33 (UTC)\n"
    );
    m.text = Some(("bb".into(), "hello\nthere".into()));
    assert_eq!(
        flat(&m),
        "Mail: Lunch on Friday\nFrom alice   2033-05-18 03:33 (UTC)\n"
    );
    m.text = Some(("aa".into(), "Shall we meet at noon?\nBring the map.".into()));
    assert_eq!(
        flat(&m),
        "Mail: Lunch on Friday\nFrom alice   2033-05-18 03:33 (UTC)\n\nShall we meet at noon?\nBring the map."
    );
    press(&mut m, &key("Esc"));
    assert_eq!((m.mode, reading(&m)), (Mode::List, None));
    assert!(flat(&m).contains(">* alice"), "the view marked nothing");
    // The plugin's next answer says it waits no longer: an opened letter says nothing to the plugin.
    m.letters.as_mut().unwrap()[0].unread = false;
    assert!(!flat(&m).contains(">*"));
    assert_eq!(press(&mut m, &key("Enter")), None);

    // REPLY: to the writer, "Re:" once, the answered letter named, the cursor in the text.
    press(&mut m, &key("r"));
    assert_eq!(m.mode, Mode::Write);
    assert_eq!(m.fields[TO], "alice");
    assert_eq!(m.fields[SUBJECT], "Re: Lunch on Friday");
    assert_eq!((m.in_reply_to.as_str(), m.focus), ("aa", TEXT));
    assert!(flat(&m).starts_with("Mail: Reply"));

    assert_eq!(
        press(
            &mut Model {
                letters: Some(vec![]),
                ..Model::default()
            },
            &key("Esc")
        ),
        Some(Effect::Quit)
    );
    assert_eq!(
        press(
            &mut Model {
                letters: Some(vec![]),
                ..Model::default()
            },
            &key("Enter")
        ),
        None
    );
    // r: THE PLUGIN READS AGAIN, and what is shown stays until it has.
    let mut again = Model {
        letters: Some(vec![letter("aa", "alice", "Lunch", "at noon", true)]),
        said: "x".into(),
        ..Model::default()
    };
    assert_eq!(press(&mut again, &key("r")), Some(Effect::Check));
    assert!(again.said.is_empty());
    assert!(flat(&again).contains(">* alice"), "{}", flat(&again));
}

#[test]
fn the_views_requests_are_the_bytes_the_plugins_tests_make_for_the_pages_queries() {
    assert_eq!(
        queries::inbox::Variables {}.request().unwrap(),
        kept("inbox.request")
    );
    assert_eq!(
        queries::letter::Variables { id: ONE.into() }
            .request()
            .unwrap(),
        kept("letter.request")
    );
}

#[test]
fn the_inbox_is_what_the_plugin_says_with_the_time_of_its_read_and_the_mark() {
    let mut m = Model::default();
    assert!(!flat(&m).contains(NOT_LIVE));
    took_inbox(&mut m, says(kept("inbox.answer")));
    assert_eq!(
        flat(&m),
        "Mail: Inbox\n  Not live, as of 2024-01-01 00:00 (UTC)\n\n\
         >* alice              2023-11-14 22:13  One  The first line of One.\n\n  \
         1 could not be opened."
    );
    assert_eq!(
        m.letters.as_deref(),
        Some(
            &[Row {
                id: ONE.into(),
                from: "alice".into(),
                subject: "One".into(),
                first_line: "The first line of One.".into(),
                time_ms: 1_700_000_000_000,
                unread: true,
            }][..]
        )
    );
    // An answer that says it IS kept current has no mark.
    took_inbox(
        &mut m,
        Ok(Live {
            block: 0,
            pending: false,
            followed: true,
            answer: kept("inbox.answer"),
        }),
    );
    assert!(!flat(&m).contains(NOT_LIVE), "{}", flat(&m));
}

#[test]
fn a_letters_text_is_the_plugins_answer_for_it_and_an_answer_without_it_changes_nothing() {
    let mut m = Model::default();
    took_inbox(&mut m, says(kept("inbox.answer")));
    press(&mut m, &key("Enter"));
    took_letter(&mut m, ONE, says(kept("letter.answer")));
    assert_eq!(
        flat(&m),
        "Mail: One\nFrom alice   2023-11-14 22:13 (UTC)\n\nThe first line of One.\nIts second line."
    );
    // No such letter, an answer that is none, a query that ended: the text stays.
    took_letter(&mut m, ONE, says(kept("letter.none.answer")));
    took_letter(&mut m, ONE, says(vec![9, 9, 9]));
    took_letter(&mut m, ONE, Err("the query ended".into()));
    assert_eq!(
        m.text,
        Some((
            ONE.to_string(),
            "The first line of One.\nIts second line.".to_string()
        ))
    );
}

#[test]
fn an_answer_that_could_not_be_said_leaves_what_is_shown_and_says_why() {
    // With nothing shown yet: no letters, and the reason, in the plugin's words.
    for (answer, why) in [
        (says(kept("inbox.nobody.answer")), "not-signed-in"),
        (says(kept("inbox.locked.answer")), "vault-locked"),
        // (Refused, as the plugin frames it: the byte 1 and the reason.)
        (says(b"\x01too many are open".to_vec()), "too many are open"),
        // (Other definitions: the byte 2. And the letter's answer is no answer of this query.)
        (says(vec![2]), UPDATED),
        (says(vec![9, 9, 9]), "the answer is not a pql response"),
        (Err("the query ended".to_string()), "the query ended"),
    ] {
        let mut m = Model::default();
        took_inbox(&mut m, answer);
        assert_eq!(
            flat(&m),
            format!("Mail: Inbox\n\n  No letters yet. Press c to write one.\n\n  Your letters could not be read: {why}")
        );
    }
    // With letters shown: they stay, with the time of their read, and the reason is said.
    let mut m = Model::default();
    took_inbox(&mut m, says(kept("inbox.answer")));
    let before = flat(&m);
    took_inbox(&mut m, Err("the query ended".into()));
    assert_eq!(
        flat(&m),
        format!("{before}\n\n  Your letters could not be read: the query ended")
    );
}

#[test]
fn the_letter_chosen_stays_the_chosen_one_when_the_inbox_is_said_again() {
    let two = |m: &mut Model| {
        m.letters = Some(vec![
            letter("zz", "carol", "Newer", "x", true),
            letter(ONE, "alice", "One", "y", true),
        ]);
    };
    // In the list, the second of two is chosen; the plugin's answer has it first: it is still the chosen one.
    let mut m = Model::default();
    two(&mut m);
    m.chosen = 1;
    took_inbox(&mut m, says(kept("inbox.answer")));
    assert_eq!(m.chosen, 0);
    // The chosen letter is gone from the answer: in the list, the choice stays within the list.
    let mut m = Model::default();
    two(&mut m);
    m.letters.as_mut().unwrap().swap(0, 1);
    m.chosen = 1;
    took_inbox(&mut m, says(kept("inbox.answer")));
    assert_eq!(m.chosen, 0);
    assert!(flat(&m).contains(">* alice"), "{}", flat(&m));
    // OPEN, and the plugin's answer has it at another place: it is still the one open and watched.
    let mut m = Model::default();
    two(&mut m);
    m.chosen = 1;
    m.mode = Mode::Read;
    took_inbox(&mut m, says(kept("inbox.answer")));
    assert_eq!(reading(&m), Some(ONE.to_string()));
    assert!(flat(&m).starts_with("Mail: One\n"), "{}", flat(&m));
    // OPEN and gone: the screen says so, no other letter is shown in its place, and none is watched.
    let mut m = Model::default();
    two(&mut m);
    m.mode = Mode::Read;
    took_inbox(&mut m, says(kept("inbox.answer")));
    assert_eq!(flat(&m), "Mail\n\n  That letter is gone.");
    assert_eq!(reading(&m), None);
}

#[test]
fn writing_a_letter() {
    let mut m = Model {
        letters: Some(vec![]),
        ..Model::default()
    };
    press(&mut m, &key("c"));
    assert_eq!((m.mode, m.focus), (Mode::Write, TO));
    // WHO IT IS FOR is made a name as it is typed: lower case, and nothing a name has not.
    typed(&mut m, "Al ice_9!");
    assert_eq!(m.fields[TO], "alice9");
    press(&mut m, &key("Backspace"));
    assert_eq!(m.fields[TO], "alice");
    press(&mut m, &key("Enter"));
    assert_eq!(m.focus, SUBJECT);
    typed(&mut m, "Hi There");
    press(&mut m, &key("Tab"));
    typed(&mut m, "One");
    assert_eq!(
        press(&mut m, &key("Enter")),
        None,
        "Enter in the text is a new line, not a send"
    );
    typed(&mut m, "Two");
    assert_eq!(
        m.fields,
        [
            "alice".to_string(),
            "Hi There".to_string(),
            "One\nTwo".to_string()
        ]
    );
    let shown = lines(&m).join("\n");
    assert!(
        shown.contains(
            "  To:      alice\n  Subject: Hi There\n> Letter:\n    One\n    Two\n\n  [ Send ]"
        ),
        "{shown}"
    );

    press(&mut m, &key("Tab"));
    assert_eq!(m.focus, SEND);
    typed(&mut m, "x");
    assert_eq!(m.fields[TEXT], "One\nTwo", "nothing is typed into Send");
    assert_eq!(press(&mut m, &key("Enter")), Some(Effect::Send));
    assert!(m.sending && lines(&m).join("\n").contains("[ Sending… ]"));
    // While it is being sent no key sends it again or changes it.
    assert_eq!(press(&mut m, &key("Enter")), None);
    assert_eq!(press(&mut m, &key("Esc")), None);
    assert_eq!(m.mode, Mode::Write);

    m.sending = false;
    press(&mut m, &key("BackTab"));
    assert_eq!(m.focus, TEXT);
    press(&mut m, &key("Esc"));
    assert_eq!(m.mode, Mode::List);
}

#[test]
fn what_became_of_a_send_is_said_plainly() {
    assert_eq!(sent_words("bob", sent::SENT), "Sent to bob.");
    assert!(sent_words("bob", sent::NO_KEY).contains("bob cannot be written to yet"));
    assert_eq!(
        sent_words("bob", sent::NO_ACCOUNT),
        "Nobody here is called bob."
    );
    assert!(sent_words("bob", sent::KEY_CHANGED).contains("safety details changed"));
    for state in [
        sent::SENT,
        sent::NO_KEY,
        sent::NO_ACCOUNT,
        sent::KEY_CHANGED,
        99,
    ] {
        let words = sent_words("bob", state).to_lowercase();
        for word in [
            "key",
            "pssz",
            "cid",
            "ipfs",
            "transaction",
            "sealed to",
            "host",
        ] {
            assert!(!words.contains(word), "{words}");
        }
    }
}
