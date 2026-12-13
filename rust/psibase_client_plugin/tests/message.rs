//! An app's message schema (`psibase_client_plugin::message`): the
//! envelope, the published document, the clear/sealed rule, and reading an
//! envelope with nothing but the published schema.

use pcp::message::{
    self, describe, describe_inside, open_envelope, MessageEnvelope, MessageError, MessageSchema,
    Messages,
};
use psibase_client_plugin as pcp;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Ping {
    pub n: u32,
    #[psio(max = 16)]
    pub word: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Pong {
    pub n: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SealedNote {
    pub nonce: [u8; 4],
    #[psio(max = 64)]
    pub text: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct NoteText {
    #[psio(max = 32)]
    pub text: String,
}

pcp::messages! {
    /// What the test app sends.
    pub enum NotesWire: app = "notes", version = 2 {
        clear Ping("ping") => Ping, max = 64;
        clear Pong("pong") => Pong, max = 64;
        sealed Note("note") => SealedNote, max = 128;
    }
    inside {
        "text" in "note" => NoteText;
    }
    calls {
        "ping": "ping" => "pong";
    }
}

pcp::messages! {
    pub enum Bare: app = "bare", version = 1 {
        clear Ping("ping") => Ping, max = 64;
    }
}

fn ping() -> NotesWire {
    NotesWire::Ping(Ping {
        n: 7,
        word: "hi".into(),
    })
}
fn note() -> NotesWire {
    NotesWire::Note(SealedNote {
        nonce: [1, 2, 3, 4],
        text: vec![9; 5],
    })
}

/// One line a vector of `tests/data/message-envelope.hex`: `name hex`.
/// The dock's TypeScript reads the SAME file (Home ui/src/peer-schema.test.ts):
/// the envelope and the published document are one definition, proved by
/// the same bytes on both sides.
fn vectors() -> Vec<(String, Vec<u8>)> {
    vec![
        ("envelope-clear".into(), ping().pack().unwrap()),
        ("envelope-sealed".into(), note().pack().unwrap()),
        ("envelope-request".into(), ping().pack_call(41).unwrap()),
        (
            "envelope-reply".into(),
            NotesWire::Pong(Pong { n: 7 }).pack_call(41).unwrap(),
        ),
        ("schema".into(), NotesWire::published()),
    ]
}

#[test]
fn the_vectors_the_dock_reads_are_these_bytes() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/message-envelope.hex"
    );
    let now: String = vectors()
        .iter()
        .map(|(name, bytes)| format!("{name} {}\n", psio::hex::to_hex(bytes)))
        .collect();
    if std::env::var("UPDATE_VECTORS").is_ok() {
        std::fs::write(path, &now).unwrap();
    }
    assert_eq!(
        std::fs::read_to_string(path).unwrap_or_default(),
        now,
        "run once with UPDATE_VECTORS=1 if the change is meant"
    );
}

#[test]
fn every_type_goes_round() {
    for message in [ping(), note(), NotesWire::Pong(Pong { n: 1 })] {
        let packed = message.pack().unwrap();
        assert_eq!(NotesWire::open(&packed).unwrap(), message);
        let header = open_envelope(&packed).unwrap();
        assert_eq!(
            (header.app.as_str(), header.r#type.as_str(), header.version),
            ("notes", message.name(), 2)
        );
        assert_eq!(header.sealed, matches!(message, NotesWire::Note(_)));
        assert_eq!(
            packed.len(),
            header.body.len() + message::overhead("notes", message.name())
        );
    }
}

#[test]
fn the_schema_lists_what_was_declared() {
    let schema = NotesWire::schema();
    assert_eq!((schema.app.as_str(), schema.version), ("notes", 2));
    let listed: Vec<(&str, bool, &str)> = schema
        .messages
        .iter()
        .map(|of| (of.name.as_str(), of.sealed, of.inside.as_str()))
        .collect();
    assert_eq!(
        listed,
        [
            ("ping", false, ""),
            ("pong", false, ""),
            ("note", true, ""),
            ("text", false, "note")
        ]
    );
    let calls: Vec<(&str, &str, &str)> = schema
        .calls
        .iter()
        .map(|call| {
            (
                call.name.as_str(),
                call.request.as_str(),
                call.reply.as_str(),
            )
        })
        .collect();
    assert_eq!(calls, [("ping", "ping", "pong")]);
    assert_eq!(
        psio::from_pssz::<MessageSchema>(&NotesWire::published()).unwrap(),
        schema
    );
}

fn envelope(app: &str, name: &str, version: u32, sealed: bool, body: Vec<u8>) -> Vec<u8> {
    psio::to_pssz(&MessageEnvelope {
        app: app.into(),
        r#type: name.into(),
        version,
        sealed,
        body,
        id: None,
    })
}

#[test]
fn what_is_refused() {
    let ping_body = psio::to_pssz(&Ping {
        n: 1,
        word: "a".into(),
    });
    let note_body = psio::to_pssz(&SealedNote::default());
    // A name the schema does not have; and one that is only ever inside.
    assert_eq!(
        NotesWire::open(&envelope("notes", "gone", 2, false, ping_body.clone())),
        Err(MessageError::UnknownType("gone".into()))
    );
    assert_eq!(
        NotesWire::open(&envelope(
            "notes",
            "text",
            2,
            false,
            psio::to_pssz(&NoteText::default())
        )),
        Err(MessageError::UnknownType("text".into()))
    );
    // A sealed type sent clear, and a clear one that claims to be sealed.
    assert_eq!(
        NotesWire::open(&envelope("notes", "note", 2, false, note_body.clone())),
        Err(MessageError::SealedSentClear("note".into()))
    );
    assert_eq!(
        NotesWire::open(&envelope("notes", "ping", 2, true, ping_body.clone())),
        Err(MessageError::ClearClaimsSealed("ping".into()))
    );
    // Another app's.
    assert_eq!(
        NotesWire::open(&envelope("bare", "ping", 2, false, ping_body.clone())),
        Err(MessageError::WrongApp)
    );
    assert_eq!(
        NotesWire::open(&Bare::Ping(Ping::default()).pack().unwrap()),
        Err(MessageError::WrongApp)
    );
    // Not an envelope; no version; a body that is not the type; one over its maximum.
    assert_eq!(NotesWire::open(&[1, 2, 3]), Err(MessageError::BadEnvelope));
    assert_eq!(
        NotesWire::open(&envelope("notes", "ping", 0, false, ping_body.clone())),
        Err(MessageError::BadEnvelope)
    );
    assert_eq!(
        NotesWire::open(&envelope("notes", "ping", 2, false, vec![1])),
        Err(MessageError::Malformed("ping".into()))
    );
    assert_eq!(
        NotesWire::open(&envelope("notes", "ping", 2, false, vec![0; 65])),
        Err(MessageError::TooLarge("ping".into()))
    );
    assert_eq!(
        NotesWire::wrap("note", vec![0; 129], None),
        Err(MessageError::TooLarge("note".into()))
    );
    assert_eq!(
        NotesWire::wrap("note", vec![7], None),
        Err(MessageError::Malformed("note".into()))
    );
    assert_eq!(
        NotesWire::wrap("text", Vec::new(), None),
        Err(MessageError::UnknownType("text".into()))
    );
}

#[test]
fn a_higher_version_reads_a_type_it_knows_and_refuses_one_it_does_not() {
    let body = psio::to_pssz(&Ping {
        n: 3,
        word: "x".into(),
    });
    assert_eq!(
        NotesWire::open(&envelope("notes", "ping", 9, false, body.clone())),
        Ok(NotesWire::Ping(Ping {
            n: 3,
            word: "x".into()
        }))
    );
    assert_eq!(
        NotesWire::open(&envelope("notes", "newer", 9, false, body)),
        Err(MessageError::UnknownType("newer".into()))
    );
}

#[test]
fn a_reader_with_only_the_published_schema_decodes() {
    let schema = psio::from_pssz::<MessageSchema>(&NotesWire::published()).unwrap();
    let said = describe(&schema, &ping().pack().unwrap()).unwrap();
    assert_eq!(
        (said.r#type.as_str(), said.sealed, said.json.as_str()),
        ("ping", false, r#"{"n":7,"word":"hi"}"#)
    );
    let sealed = describe(&schema, &note().pack().unwrap()).unwrap();
    assert!(sealed.sealed);
    assert_eq!(sealed.json, r#"{"nonce":[1,2,3,4],"text":[9,9,9,9,9]}"#);
    // What is inside, once whoever has the key opened it.
    let plain = psio::to_pssz(&NoteText {
        text: "dear".into(),
    });
    assert_eq!(
        describe_inside(&schema, "note", &plain).unwrap(),
        ("text".to_string(), r#"{"text":"dear"}"#.to_string())
    );
    // The same refusals as the typed reader.
    assert_eq!(
        describe(
            &schema,
            &envelope(
                "notes",
                "note",
                2,
                false,
                psio::to_pssz(&SealedNote::default())
            )
        ),
        Err(MessageError::SealedSentClear("note".into()))
    );
    assert_eq!(
        describe(&schema, &envelope("notes", "nope", 2, false, Vec::new())),
        Err(MessageError::UnknownType("nope".into()))
    );
    assert_eq!(
        describe(&schema, &Bare::Ping(Ping::default()).pack().unwrap()),
        Err(MessageError::WrongApp)
    );
}

// ------------------------------------------------------------------ calls

use pcp::message_calls::{mailable, well_formed, CallError, Heard, Pairing, CALL_MS};

/// An instance of an account: `(account, instance)`.
type At = (&'static str, u8);
type Calls = Pairing<NotesWire, &'static str, At>;

fn pong(n: u32) -> NotesWire {
    NotesWire::Pong(Pong { n })
}

#[test]
fn replies_are_matched_to_their_request_and_labelled_and_nobody_picks() {
    let mut alice: Calls = Pairing::new(41);
    let (mut phone, mut laptop): (Calls, Calls) = (Pairing::new(1), Pairing::new(1));
    // To every instance of bob.
    let (id, request) = alice.ask("bob", None, &ping(), 1000).unwrap();
    assert_eq!((id, open_envelope(&request).unwrap().id), (41, Some(41)));
    for (bob, n) in [(&mut phone, 1), (&mut laptop, 2)] {
        let Ok(Heard::Request { id, call, request }) =
            bob.heard("alice", ("alice", 9), &request, 1001)
        else {
            panic!("not a request")
        };
        assert_eq!((id, call, request), (41, "ping", ping()));
        let answer = bob.answer(("alice", 9), id, &pong(n), 1002).unwrap();
        assert_eq!(
            alice.heard("bob", ("bob", n as u8), &answer, 1003),
            Ok(Heard::Reply {
                id: 41,
                reply: pong(n)
            })
        );
        // The same instance cannot answer the same request twice, here or there.
        assert_eq!(
            bob.answer(("alice", 9), id, &pong(n), 1004),
            Err(CallError::Unsolicited)
        );
        assert_eq!(
            alice.heard("bob", ("bob", n as u8), &answer, 1004),
            Err(CallError::Unsolicited)
        );
    }
    // BOTH replies, each with the full address of who sent it: the app chooses.
    assert_eq!(
        alice.replies(41),
        [(("bob", 1), pong(1)), (("bob", 2), pong(2))]
    );
    assert_eq!(alice.close(41).len(), 2);
    assert_eq!(alice.waiting(), 0);
    assert_eq!(
        alice.heard("bob", ("bob", 3), &pong(3).pack_call(41).unwrap(), 1005),
        Err(CallError::Unsolicited)
    );
}

#[test]
fn an_unsolicited_reply_is_refused() {
    let mut alice: Calls = Pairing::new(1);
    // Nothing was asked.
    assert_eq!(
        alice.heard("bob", ("bob", 1), &pong(1).pack_call(1).unwrap(), 0),
        Err(CallError::Unsolicited)
    );
    // Asked of ONE instance of bob: another instance of bob was never sent it, nor was carol; and another number is not it.
    let (id, _) = alice.ask("bob", Some(("bob", 1)), &ping(), 0).unwrap();
    assert_eq!(
        alice.heard("bob", ("bob", 2), &pong(1).pack_call(id).unwrap(), 1),
        Err(CallError::Unsolicited)
    );
    assert_eq!(
        alice.heard("carol", ("carol", 1), &pong(1).pack_call(id).unwrap(), 1),
        Err(CallError::Unsolicited)
    );
    assert_eq!(
        alice.heard("bob", ("bob", 1), &pong(1).pack_call(id + 1).unwrap(), 1),
        Err(CallError::Unsolicited)
    );
    assert_eq!(alice.replies(id), []);
    assert_eq!(
        alice.heard("bob", ("bob", 1), &pong(1).pack_call(id).unwrap(), 1),
        Ok(Heard::Reply { id, reply: pong(1) })
    );
    // A broadcast to bob is not answered by carol.
    let (all, _) = alice.ask("bob", None, &ping(), 2).unwrap();
    assert_eq!(
        alice.heard("carol", ("carol", 1), &pong(1).pack_call(all).unwrap(), 3),
        Err(CallError::Unsolicited)
    );
    // A reply nobody asked for cannot be made either.
    assert_eq!(
        alice.answer(("bob", 1), 9, &pong(1), 1),
        Err(CallError::Unsolicited)
    );
    // A type that is no call's half takes no id, sent or received.
    assert_eq!(
        note().pack_call(3),
        Err(MessageError::NotACall("note".into()))
    );
    let forged = psio::to_pssz(&MessageEnvelope {
        app: "notes".into(),
        r#type: "note".into(),
        version: 2,
        sealed: true,
        body: psio::to_pssz(&SealedNote::default()),
        id: Some(3),
    });
    assert_eq!(
        alice.heard("bob", ("bob", 1), &forged, 1),
        Err(CallError::Message(MessageError::NotACall("note".into())))
    );
    assert!(matches!(
        alice.ask("bob", None, &note(), 1),
        Err(CallError::Message(MessageError::NotACall(_)))
    ));
}

#[test]
fn a_request_times_out() {
    let mut alice: Calls = Pairing::new(1);
    let mut bob: Calls = Pairing::new(1);
    let (id, request) = alice.ask("bob", None, &ping(), 0).unwrap();
    let Ok(Heard::Request { .. }) = bob.heard("alice", ("alice", 1), &request, 1) else {
        panic!()
    };
    assert_eq!(alice.expire(CALL_MS - 1), []);
    assert_eq!(alice.waiting(), 1);
    // Over, with the replies it had: none.
    assert_eq!(alice.expire(CALL_MS), [(id, vec![])]);
    // The reply that comes after is unsolicited; and bob's time to answer is over too.
    assert_eq!(
        alice.heard(
            "bob",
            ("bob", 1),
            &pong(1).pack_call(id).unwrap(),
            CALL_MS + 1
        ),
        Err(CallError::Unsolicited)
    );
    assert_eq!(
        bob.answer(("alice", 1), id, &pong(1), CALL_MS + 1),
        Err(CallError::Unsolicited)
    );
}

#[test]
fn a_call_does_not_go_to_a_mailbox() {
    let request = ping().pack_call(5).unwrap();
    assert_eq!(
        mailable(&request),
        Err(MessageError::NotACall("ping".into()))
    );
    assert_eq!(
        NotesWire::open_stored(&request),
        Err(MessageError::NotACall("ping".into()))
    );
    // The same type one way is a message like any other.
    let plain = ping().pack().unwrap();
    assert_eq!(mailable(&plain), Ok(()));
    assert_eq!(NotesWire::open_stored(&plain), Ok(ping()));
}

#[test]
fn calls_must_be_well_formed() {
    let mut schema = NotesWire::schema();
    assert_eq!(well_formed(&schema), Ok(()));
    schema.calls[0].reply = "ping".into();
    assert!(well_formed(&schema).is_err());
    schema.calls[0].reply = "text".into();
    assert!(well_formed(&schema).is_err());
    let mut twice = NotesWire::schema();
    twice.calls.push(pcp::message::MessageCall {
        name: "back".into(),
        request: "pong".into(),
        reply: "ping".into(),
    });
    assert!(well_formed(&twice).is_err());
}
