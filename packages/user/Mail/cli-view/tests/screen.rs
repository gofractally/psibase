//! What the terminal view says, as text, and what each key does.

use mail_cli_view::{lines, press, sent_words, when, Effect, Mode, Model, SEND, SUBJECT, TEXT, TO};
use mail_client_api::{sent, Message};
use psibase_client_plugin::term::Key;

fn key(code: &str) -> Key {
    Key {
        code: code.into(),
        ..Key::default()
    }
}

fn letter(id: &str, from: &str, subject: &str, body: &str, unread: bool) -> Message {
    Message {
        id: id.into(),
        from: from.into(),
        to: "bob".into(),
        subject: subject.into(),
        first_line: body.lines().next().unwrap_or("").into(),
        body: body.into(),
        time_ms: 2_000_000_000_000,
        order_ms: 2_000_000_000_000,
        in_reply_to: String::new(),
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
}

#[test]
fn the_inbox_a_letter_and_the_empty_states() {
    let flat = |m: &Model| lines(m).join("\n");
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
                "Shall we meet at noon?\nBring the map.",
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

    // OPENING an unread letter says so ONCE; an opened one says nothing.
    assert_eq!(
        press(&mut m, &key("Enter")),
        Some(Effect::Opened("aa".into()))
    );
    assert_eq!(m.mode, Mode::Read);
    let read = flat(&m);
    assert!(read.starts_with("Mail: Lunch on Friday\nFrom alice   2033-05-18 03:33 (UTC)\n\nShall we meet at noon?\nBring the map."), "{read}");
    press(&mut m, &key("Esc"));
    assert_eq!(m.mode, Mode::List);
    assert!(!flat(&m).contains(">*"), "it is no longer marked unread");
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
    let mut again = Model {
        letters: Some(vec![]),
        said: "x".into(),
        ..Model::default()
    };
    assert_eq!(press(&mut again, &key("r")), Some(Effect::Load));
    assert!(again.letters.is_none() && again.said.is_empty());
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
