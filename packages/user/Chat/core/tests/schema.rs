//! Chat's message schema (`chat_core::schema`): every declared type goes
//! round through the envelope, the published document is the file the site
//! serves and says what the Rust types say, what is refused, which type
//! rides which carrier, and the clear signed messages (`chat_core::clear`).

mod common;
use chat_core::clear::{
    make_knock, make_room_line, make_room_note, make_welcome, verify_knock, verify_welcome,
    ClearError, KNOCK_WINDOW_MS,
};
use chat_core::hello::make_hello;
use chat_core::schema::{self, Carrier, ChatWire, MessageError, MessageSchema, Messages, Refused};
use chat_core::seal::seal;
use chat_core::wire::*;
use common::*;
use psibase_client_plugin::message::{describe, describe_inside, open_envelope, MessageEnvelope};

const ID: [u8; 16] = [7; 16];
const SALT: [u8; 16] = [5; 16];

fn sealed(body: Body) -> Sealed {
    let alice = who(1);
    let message = Message {
        id: ID,
        conv: ID,
        sent_ms: 5,
        body,
    };
    seal(
        &alice.id,
        alice.account,
        1,
        &[alice.pin()],
        &message,
        &rnd(1),
    )
    .unwrap()
}

fn intro() -> Body {
    Body::Intro(Intro {
        from_device: ID,
        to_device: None,
        cid: [1; 8],
        what: IntroWhat::Hello,
    })
}

fn a_line(text: &str) -> RoomLine {
    let alice = who(1);
    make_room_line(
        &alice.id,
        named("lobby"),
        SALT,
        alice.account,
        1,
        1000,
        0,
        text,
        Some([9; 16]),
        &[[8; 16]],
    )
    .unwrap()
}

fn pin_note() -> RoomNote {
    let alice = who(1);
    make_room_note(
        &alice.id,
        named("lobby"),
        alice.account,
        1,
        1000,
        RoomNoteWhat::Pin(Some([9; 16])),
    )
    .unwrap()
}

/// One of every type an envelope may name, BY ITS NAME: a type added to the
/// schema with no line here fails `every_declared_type_goes_round`.
fn sample(name: &str) -> Option<ChatWire> {
    let alice = who(1);
    let space = Space {
        kind: SPACE_MESSAGES,
        conv: ID,
    };
    let knock = make_knock(&alice.id, alice.account, 1, who(2).account, 1000, [3; 16]);
    Some(match name {
        "mail" => ChatWire::Mail(sealed(Body::Text(Text {
            text: "hello".into(),
            reply_to: None,
            attachments: vec![],
        }))),
        "intro" => ChatWire::Intro(sealed(intro())),
        "knock" => ChatWire::Knock(knock),
        "welcome" => ChatWire::Welcome(make_welcome(&who(2).id, who(2).account, 1, &knock, 2000)),
        "room-line" => ChatWire::RoomLine(a_line("good morning")),
        "room-note" => ChatWire::RoomNote(pin_note()),
        "room-ask" => ChatWire::RoomAsk(RoomAsk {
            room: named("lobby").clone(),
            wanted: vec![[9; 16]],
            range: Some(RoomRange {
                after: None,
                before: RoomKey {
                    at_ms: 1000,
                    id: [8; 16],
                },
            }),
            most: 20,
        }),
        "room-answer" => ChatWire::RoomAnswer(RoomAnswer {
            room: named("lobby").clone(),
            notes: vec![pin_note()],
            lines: vec![a_line("good morning")],
            whole: true,
            start: false,
        }),
        "hello" => ChatWire::Hello(make_hello(
            &alice.id,
            alice.account,
            1,
            ID,
            [1; 32],
            [2; 32],
            [3; 32],
        )),
        "proof" => ChatWire::Proof(Proof { sig: [4; 64] }),
        "part" => ChatWire::Part(Part {
            id: ID,
            index: 1,
            count: 2,
            bytes: vec![1, 2, 3],
        }),
        "typing" => ChatWire::Typing(Typing { conv: ID, on: true }),
        "ack" => ChatWire::Ack(Ack { ids: vec![ID] }),
        "call" => ChatWire::Call(Call {
            call: ID,
            what: CallWhat::Ring(Ring {
                conv: ID,
                video: true,
            }),
        }),
        "call-offer" => ChatWire::CallOffer(CallOffer {
            call: ID,
            conv: ID,
            offer: CallSdp {
                video: true,
                sdp: "v=0".into(),
            },
        }),
        "call-answer" => ChatWire::CallAnswer(CallAnswer {
            call: ID,
            answer: CallSdp {
                video: false,
                sdp: "v=0".into(),
            },
        }),
        "call-bind" => ChatWire::CallBind(CallBind {
            call: ID,
            fp_local: [1; 32],
            fp_remote: [2; 32],
            sig: [3; 64],
        }),
        "summary" => ChatWire::Summary(Summary {
            space,
            count: 3,
            xor: ID,
        }),
        "have" => ChatWire::Have(Have {
            space,
            more: true,
            ids: vec![ID],
        }),
        "want" => ChatWire::Want(Want {
            space,
            ids: vec![ID],
        }),
        "fetched" => ChatWire::Fetched(Fetched {
            space,
            sent: 2,
            missing: 1,
        }),
        "state" => ChatWire::State(StateEntries {
            entries: vec![Entry {
                key: "k".into(),
                value: vec![1],
                lamport: 2,
                device: ID,
                deleted: false,
            }],
        }),
        _ => return None,
    })
}

/// What each sealed type opens to, by the inner type's name.
fn inside(name: &str) -> Option<Message> {
    let body = match name {
        "message" => Body::Group(GroupOps {
            ops: vec![SignedOp::default()],
        }),
        "introduction" => intro(),
        _ => return None,
    };
    Some(Message {
        id: ID,
        conv: ID,
        sent_ms: 5,
        body,
    })
}

const SEALED: [&str; 2] = ["mail", "intro"];

#[test]
fn every_declared_type_goes_round() {
    let schema = ChatWire::schema();
    assert_eq!((schema.app.as_str(), schema.version), ("chat", 3));
    let published: MessageSchema = psio::from_pssz(&schema::published()).unwrap();
    for of in &schema.messages {
        if !of.inside.is_empty() {
            // An inner type: never named by an envelope; decoded, by the published schema, once its sealed type is opened.
            let plain = inside(&of.name).unwrap_or_else(|| {
                panic!(
                    "no sample of the inner type \"{}\": add one to this test",
                    of.name
                )
            });
            assert!(
                SEALED.contains(&of.inside.as_str()),
                "{} is inside a type that is not sealed",
                of.name
            );
            let (name, json) =
                describe_inside(&published, &of.inside, &psio::to_pssz(&plain)).unwrap();
            assert_eq!(name, of.name);
            assert_eq!(
                psio::from_json::<Message>(&json).ok().as_ref(),
                Some(&plain),
                "{json}"
            );
            assert!(matches!(
                ChatWire::wrap(&of.name, psio::to_pssz(&plain), None),
                Err(MessageError::UnknownType(_))
            ));
            continue;
        }
        let message = sample(&of.name).unwrap_or_else(|| {
            panic!(
                "no sample of the type \"{}\": add one to this test",
                of.name
            )
        });
        assert_eq!(message.name(), of.name);
        // CLEAR OR SEALED is what the schema says, and only these two are sealed.
        assert_eq!(of.sealed, SEALED.contains(&of.name.as_str()), "{}", of.name);
        let packed = schema::pack(&message).unwrap();
        assert_eq!(ChatWire::open(&packed), Ok(message.clone()), "{}", of.name);
        let header = open_envelope(&packed).unwrap();
        assert_eq!(
            (
                header.app.as_str(),
                header.r#type.as_str(),
                header.version,
                header.sealed,
                header.id
            ),
            ("chat", of.name.as_str(), 3, of.sealed, None)
        );
        // The flag turned: refused, each way.
        let turned = psio::to_pssz(&MessageEnvelope {
            sealed: !header.sealed,
            ..header.clone()
        });
        let expected = if of.sealed {
            MessageError::SealedSentClear(of.name.clone())
        } else {
            MessageError::ClearClaimsSealed(of.name.clone())
        };
        assert_eq!(ChatWire::open(&turned), Err(expected), "{}", of.name);
        // Under another app's label: refused.
        assert_eq!(
            ChatWire::open(&psio::to_pssz(&MessageEnvelope {
                app: "forum".into(),
                ..header.clone()
            })),
            Err(MessageError::WrongApp)
        );
        // A READER WITH ONLY THE PUBLISHED SCHEMA decodes it (a terminal, a developer's tool).
        let said = describe(&published, &packed).unwrap();
        assert_eq!(
            (said.r#type.as_str(), said.sealed),
            (of.name.as_str(), of.sealed)
        );
        assert!(said.json.starts_with('{'), "{}: {}", of.name, said.json);
    }
    assert_eq!(schema.messages.len(), 24);
}

#[test]
fn the_published_schema_is_the_file_the_site_serves() {
    // `site-settings/message-schema` is packed into the site as it is
    // (`cargo-psibase package`: the service's `data`). It is GENERATED: run
    // once with UPDATE_SCHEMA=1 after a change that is meant, and say in
    // MESSAGE-SCHEMA.md what changed (a new version adds; it does not change
    // what an older reader reads).
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../site-settings/message-schema"
    );
    let now = schema::published();
    // What it says, in words: every type, clear or sealed, and the calls.
    let published: MessageSchema = psio::from_pssz(&now).unwrap();
    let names: Vec<String> = published
        .messages
        .iter()
        .map(|of| {
            format!(
                "{}{}{}",
                of.name,
                if of.sealed { " sealed" } else { " clear" },
                if of.inside.is_empty() {
                    String::new()
                } else {
                    format!(" in {}", of.inside)
                }
            )
        })
        .collect();
    assert_eq!(
        names,
        [
            "mail sealed",
            "intro sealed",
            "knock clear",
            "welcome clear",
            "room-line clear",
            "hello clear",
            "proof clear",
            "part clear",
            "typing clear",
            "ack clear",
            "call clear",
            "call-offer clear",
            "call-answer clear",
            "call-bind clear",
            "summary clear",
            "have clear",
            "want clear",
            "fetched clear",
            "state clear",
            "room-note clear",
            "room-ask clear",
            "room-answer clear",
            "message clear in mail",
            "introduction clear in intro",
        ]
    );
    let calls: Vec<String> = published
        .calls
        .iter()
        .map(|call| format!("{}: {} -> {}", call.name, call.request, call.reply))
        .collect();
    assert_eq!(
        calls,
        [
            "knock: knock -> welcome",
            "call: call-offer -> call-answer",
            "sync: summary -> have",
            "fetch: want -> fetched",
            "earlier: room-ask -> room-answer"
        ]
    );
    // And its bytes are the file's.
    if std::env::var("UPDATE_SCHEMA").is_ok() {
        std::fs::write(path, &now).unwrap();
    }
    assert!(
        std::fs::read(path).unwrap_or_default() == now,
        "the published schema changed: UPDATE_SCHEMA=1 if it is meant"
    );
    println!("SIZE the published schema: {} bytes", now.len());
}

#[test]
fn an_unknown_type_and_a_bare_sealed_are_refused() {
    let mail = sealed(Body::Text(Text {
        text: "x".into(),
        reply_to: None,
        attachments: vec![],
    }));
    let body = psio::to_pssz(&mail);
    let envelope = |name: &str, sealed: bool, version: u32| {
        psio::to_pssz(&MessageEnvelope {
            app: "chat".into(),
            r#type: name.into(),
            version,
            sealed,
            body: body.clone(),
            id: None,
        })
    };
    assert_eq!(
        schema::open(Carrier::Mailbox, &envelope("letter", true, 1)),
        Err(Refused::Message(MessageError::UnknownType("letter".into())))
    );
    // A type of a LATER version that this build does not know: refused; one it knows, from a later version: read.
    assert_eq!(
        schema::open(Carrier::Mailbox, &envelope("letter", true, 4)),
        Err(Refused::Message(MessageError::UnknownType("letter".into())))
    );
    assert!(schema::open(Carrier::Mailbox, &envelope("mail", true, 4)).is_ok());
    // SEALED SENT CLEAR.
    assert_eq!(
        schema::open(Carrier::Mailbox, &envelope("mail", false, 1)),
        Err(Refused::Message(MessageError::SealedSentClear(
            "mail".into()
        )))
    );
    // NO LEGACY: what the mailbox carried before (a bare packed `Sealed`) is not an envelope.
    assert!(matches!(
        schema::open(Carrier::Mailbox, &body),
        Err(Refused::Message(MessageError::BadEnvelope))
    ));
    // A clear type that claims to be sealed.
    let knock = psio::to_pssz(&make_knock(&who(1).id, 1001, 1, 1002, 0, [0; 16]));
    let claims = psio::to_pssz(&MessageEnvelope {
        app: "chat".into(),
        r#type: "knock".into(),
        version: 1,
        sealed: true,
        body: knock,
        id: None,
    });
    assert_eq!(
        schema::open(Carrier::Peer, &claims),
        Err(Refused::Message(MessageError::ClearClaimsSealed(
            "knock".into()
        )))
    );
    // Over the carrier's size: before anything is read.
    assert_eq!(
        schema::open(Carrier::Mailbox, &vec![0; MAX_MAILBOX + 1]),
        Err(Refused::TooLarge)
    );
}

#[test]
fn each_type_rides_only_the_carriers_that_protect_it() {
    let all: Vec<ChatWire> = ChatWire::schema()
        .messages
        .iter()
        .filter(|of| of.inside.is_empty())
        .map(|of| sample(&of.name).unwrap())
        .collect();
    let taken = |carrier: Carrier| -> Vec<&'static str> {
        all.iter()
            .filter(|message| schema::open(carrier, &schema::pack(message).unwrap()).is_ok())
            .map(|message| message.name())
            .collect()
    };
    // The chain's mailbox keeps SEALED mail and nothing else: no clear type, not even a knock.
    assert_eq!(taken(Carrier::Mailbox), ["mail"]);
    // Through the dock (the node passes it and could read it): what is sealed, and what is clear, signed and without content.
    // (And a `part`: a piece of an `intro` larger than the introducer passes at once. Its bytes are sealed.)
    assert_eq!(taken(Carrier::Peer), ["intro", "knock", "welcome", "part"]);
    assert_eq!(taken(Carrier::Signal), ["intro", "part"]);
    assert_eq!(taken(Carrier::Handshake), ["hello", "proof"]);
    assert_eq!(
        taken(Carrier::Room),
        ["room-line", "room-note", "room-ask", "room-answer"]
    );
    // A room's line, a note on one, an ask for earlier ones and its answer ride the room's carrier and nothing else.
    for name in ["room-line", "room-note", "room-ask", "room-answer"] {
        for carrier in [
            Carrier::Mailbox,
            Carrier::Peer,
            Carrier::Signal,
            Carrier::Handshake,
            Carrier::Channel,
        ] {
            assert!(!taken(carrier).contains(&name), "{name} by {carrier:?}");
        }
    }
    // What is clear and unsigned rides only a verified channel.
    for name in [
        "typing",
        "ack",
        "call",
        "call-offer",
        "call-answer",
        "summary",
        "have",
        "want",
        "fetched",
        "state",
    ] {
        assert!(taken(Carrier::Channel).contains(&name), "{name}");
    }
    assert_eq!(
        schema::open(
            Carrier::Peer,
            &schema::pack(&sample("typing").unwrap()).unwrap()
        ),
        Err(Refused::WrongCarrier("typing"))
    );
}

#[test]
fn a_call_is_never_taken_from_the_mailbox() {
    // (No type the mailbox takes is a call's half; and were one declared so, the carrier refuses an id.)
    let mail = sample("mail").unwrap();
    assert_eq!(
        mail.pack_call(1),
        Err(MessageError::NotACall("mail".into()))
    );
    let ChatWire::Mail(inner) = mail else {
        panic!()
    };
    let forged = psio::to_pssz(&MessageEnvelope {
        app: "chat".into(),
        r#type: "mail".into(),
        version: 1,
        sealed: true,
        body: psio::to_pssz(&inner),
        id: Some(1),
    });
    assert_eq!(
        schema::open(Carrier::Mailbox, &forged),
        Err(Refused::Message(MessageError::NotACall("mail".into())))
    );
    // A room's devices keep its lines and notes too: one with a call's id is refused there. An ask for earlier
    // messages and its answer are kept by nobody, and are a call.
    let (line, note) = (sample("room-line").unwrap(), sample("room-note").unwrap());
    let knock = sample("knock").unwrap();
    assert!(
        Carrier::Mailbox.stores(&sample("mail").unwrap())
            && Carrier::Room.stores(&line)
            && Carrier::Room.stores(&note)
            && !Carrier::Peer.stores(&knock)
            && !Carrier::Channel.stores(&sample("want").unwrap())
    );
    for name in ["room-ask", "room-answer"] {
        let half = sample(name).unwrap();
        assert_eq!(
            schema::open(Carrier::Room, &half.pack_call(u64::MAX).unwrap()),
            Ok((half, Some(u64::MAX))),
            "{name}"
        );
    }
    // On a live carrier a request has its id.
    let request = knock.pack_call(9).unwrap();
    assert_eq!(schema::open(Carrier::Peer, &request), Ok((knock, Some(9))));
    assert_eq!(
        psibase_client_plugin::message_calls::mailable(&request),
        Err(MessageError::NotACall("knock".into()))
    );
}

#[test]
fn a_knock_says_who_and_nothing_else_and_is_its_senders() {
    let (alice, bob, carol) = (who(1), who(2), who(3));
    let knock = make_knock(&alice.id, alice.account, 1, bob.account, 10_000, [5; 16]);
    // NO CONTENT: who, to whom, when, a nonce, a signature. 109 bytes of fixed fields.
    assert_eq!(psio::to_pssz(&knock).len(), 8 + 4 + 8 + 8 + 16 + 64);
    assert_eq!(
        verify_knock(&knock, alice.account, bob.account, &alice.pin(), 10_500),
        Ok(())
    );
    // Not for carol; not from the account the carrier names; not under another key or version; not changed; not old.
    assert_eq!(
        verify_knock(&knock, alice.account, carol.account, &alice.pin(), 10_500),
        Err(ClearError::NotForMe)
    );
    assert_eq!(
        verify_knock(&knock, carol.account, bob.account, &carol.pin(), 10_500),
        Err(ClearError::WrongSender)
    );
    // Nor under a key row that is another account's, though it holds the sender's own key.
    let mut borrowed = alice.pin();
    borrowed.account = carol.account;
    assert_eq!(
        verify_knock(&knock, alice.account, bob.account, &borrowed, 10_500),
        Err(ClearError::WrongSender)
    );
    let mut other = alice.pin();
    other.version = 2;
    assert_eq!(
        verify_knock(&knock, alice.account, bob.account, &other, 10_500),
        Err(ClearError::WrongKeyVersion)
    );
    let mut forged = alice.pin();
    forged.sign = carol.pin().sign;
    assert_eq!(
        verify_knock(&knock, alice.account, bob.account, &forged, 10_500),
        Err(ClearError::BadSignature)
    );
    let mut changed = knock.clone();
    changed.knock.at_ms += 1;
    assert_eq!(
        verify_knock(&changed, alice.account, bob.account, &alice.pin(), 10_500),
        Err(ClearError::BadSignature)
    );
    assert_eq!(
        verify_knock(
            &knock,
            alice.account,
            bob.account,
            &alice.pin(),
            10_000 + KNOCK_WINDOW_MS + 1
        ),
        Err(ClearError::Stale)
    );

    // The welcome answers THAT knock, from the account knocked at.
    let welcome = make_welcome(&bob.id, bob.account, 1, &knock, 11_000);
    assert_eq!(
        verify_welcome(&welcome, &knock.knock, &bob.pin(), 11_500),
        Ok(())
    );
    let another = make_knock(&alice.id, alice.account, 1, bob.account, 10_000, [6; 16]);
    assert_eq!(
        verify_welcome(&welcome, &another.knock, &bob.pin(), 11_500),
        Err(ClearError::WrongKnock)
    );
    assert_eq!(
        verify_welcome(
            &make_welcome(&carol.id, carol.account, 1, &knock, 11_000),
            &knock.knock,
            &carol.pin(),
            11_500
        ),
        Err(ClearError::WrongSender)
    );
    let mut forged = bob.pin();
    forged.sign = carol.pin().sign;
    assert_eq!(
        verify_welcome(&welcome, &knock.knock, &forged, 11_500),
        Err(ClearError::BadSignature)
    );
    // Nor under a key row that is another account's; nor under another version of the key; nor old.
    let mut borrowed = bob.pin();
    borrowed.account = carol.account;
    assert_eq!(
        verify_welcome(&welcome, &knock.knock, &borrowed, 11_500),
        Err(ClearError::WrongSender)
    );
    let mut other = bob.pin();
    other.version = 2;
    assert_eq!(
        verify_welcome(&welcome, &knock.knock, &other, 11_500),
        Err(ClearError::WrongKeyVersion)
    );
    assert_eq!(
        verify_welcome(
            &welcome,
            &knock.knock,
            &bob.pin(),
            11_000 + KNOCK_WINDOW_MS + 1
        ),
        Err(ClearError::Stale)
    );
    // A welcome to somebody else's knock is not this knock's, though the two have one nonce.
    let carols = make_knock(&carol.id, carol.account, 1, bob.account, 10_000, [5; 16]);
    assert_eq!(
        verify_welcome(
            &make_welcome(&bob.id, bob.account, 1, &carols, 11_000),
            &knock.knock,
            &bob.pin(),
            11_500
        ),
        Err(ClearError::WrongKnock)
    );
}

#[test]
fn a_room_line_names_the_messages_its_writer_held_inside_what_it_signs() {
    let alice = who(1);
    let held: [[u8; 16]; 4] = [[1; 16], [2; 16], [3; 16], [4; 16]];
    let make = |after: &[[u8; 16]]| {
        make_room_line(
            &alice.id,
            named("lobby"),
            SALT,
            alice.account,
            1,
            1000,
            0,
            "x",
            None,
            after,
        )
    };
    // As many as the bound, those given and in the order given; and none.
    let line = make(&held[..MAX_ROOM_AFTER]).unwrap();
    assert_eq!(line.line.after, held[..MAX_ROOM_AFTER]);
    assert_eq!(line_believed(&line, &alice.pin()), Ok(()));
    assert_eq!(make(&[]).unwrap().line.after, Vec::<[u8; 16]>::new());
    // One more than the bound is no line: it is not made, does not pack and does not verify.
    let mut over = line.clone();
    over.line.after = held.to_vec();
    assert_eq!(
        (
            make(&held).err(),
            psio::try_to_pssz(&over).is_err(),
            line_believed(&over, &alice.pin())
        ),
        (
            Some(ClearError::Malformed),
            true,
            unsigned(ClearError::Malformed)
        )
    );
    // INSIDE WHAT IS SIGNED: one fewer, none, another message, another order; and one more, on a line that named
    // fewer than it may.
    let two = make(&held[..2]).unwrap();
    let changed: Vec<_> = [
        (&line, (|l| l.line.after.truncate(2)) as fn(&mut RoomLine)),
        (&line, |l| l.line.after.clear()),
        (&line, |l| l.line.after[1][0] ^= 1),
        (&line, |l| l.line.after.swap(0, 2)),
        (&two, |l| l.line.after.push([3; 16])),
    ]
    .into_iter()
    .map(|(of, change)| {
        let mut changed = of.clone();
        change(&mut changed);
        line_believed(&changed, &alice.pin())
    })
    .collect();
    assert_eq!(changed, [unsigned(ClearError::BadSignature); 5]);
    // The largest line there is: signed, packed on its own, and whole through the room's carrier.
    let largest = make_room_line(
        &alice.id,
        named(&"r".repeat(MAX_ROOM_NAME)),
        SALT,
        alice.account,
        u32::MAX,
        u64::MAX,
        u32::MAX,
        &"x".repeat(MAX_ROOM_TEXT),
        Some([9; 16]),
        &held[..MAX_ROOM_AFTER],
    )
    .unwrap();
    assert_eq!(
        unpack::<RoomLine>(&pack(&largest).unwrap()),
        Ok(largest.clone())
    );
    let packed = schema::pack(&ChatWire::RoomLine(largest.clone())).unwrap();
    assert_eq!(
        schema::open(Carrier::Room, &packed),
        Ok((ChatWire::RoomLine(largest), None))
    );
}

#[test]
fn a_room_line_is_clear_and_signed_by_its_author_within_its_bounds() {
    let (alice, bob) = (who(1), who(2));
    let line = make_room_line(
        &alice.id,
        named("lobby"),
        SALT,
        alice.account,
        1,
        1000,
        0,
        "good morning",
        Some([9; 16]),
        &[],
    )
    .unwrap();
    assert_eq!(line_believed(&line, &alice.pin()), Ok(()));
    // Through the envelope, as a room's log will carry it.
    let packed = schema::pack(&ChatWire::RoomLine(line.clone())).unwrap();
    assert!(!open_envelope(&packed).unwrap().sealed);
    assert_eq!(
        schema::open(Carrier::Room, &packed),
        Ok((ChatWire::RoomLine(line.clone()), None))
    );
    // Anything changed: the text, the room it is said in, its author, what it answers.
    for change in [
        |l: &mut RoomLine| l.line.text.push('!'),
        |l: &mut RoomLine| l.line.room = named("other").clone(),
        |l: &mut RoomLine| l.line.reply_to = None,
        |l: &mut RoomLine| l.line.at_ms += 1,
        |l: &mut RoomLine| l.line.expire += 1,
        |l: &mut RoomLine| l.line.salt[0] ^= 1,
    ] {
        let mut changed = line.clone();
        change(&mut changed);
        assert_eq!(
            line_believed(&changed, &alice.pin()),
            unsigned(ClearError::BadSignature)
        );
    }
    assert_eq!(
        line_believed(&line, &bob.pin()),
        unsigned(ClearError::WrongSender)
    );
    let mut other = alice.pin();
    other.version = 2;
    assert_eq!(
        line_believed(&line, &other),
        unsigned(ClearError::WrongKeyVersion)
    );
    // Bounds: a room's name is 3 to 32 bytes, a line 1 to MAX_ROOM_TEXT.
    let make = |room: &str, text: &str| {
        make_room_line(
            &alice.id,
            named(room),
            SALT,
            alice.account,
            1,
            1,
            0,
            text,
            None,
            &[],
        )
    };
    assert!(
        make("abc", "x").is_ok()
            && make(&"r".repeat(MAX_ROOM_NAME), &"x".repeat(MAX_ROOM_TEXT)).is_ok()
    );
    for (room, text) in [
        ("ab", "x".to_string()),
        (&*"r".repeat(MAX_ROOM_NAME + 1), "x".to_string()),
        ("lobby", String::new()),
        ("lobby", "x".repeat(MAX_ROOM_TEXT + 1)),
    ] {
        assert_eq!(
            make(room, &text).err(),
            Some(ClearError::Malformed),
            "{room:?}"
        );
    }
    // One that is over a bound does not unpack, and one made by hand with a short name does not verify.
    let mut long = line.clone();
    long.line.text = "x".repeat(MAX_ROOM_TEXT + 1);
    assert!(psio::try_to_pssz(&long).is_err());
    let mut short = line.clone();
    short.line.room = named("ab").clone();
    assert_eq!(
        line_believed(&short, &alice.pin()),
        unsigned(ClearError::Malformed)
    );
    assert!(
        schema::pack(&ChatWire::RoomLine(
            make(&"r".repeat(MAX_ROOM_NAME), &"x".repeat(MAX_ROOM_TEXT)).unwrap()
        ))
        .unwrap()
        .len()
            <= Carrier::Room.max()
    );
}

#[test]
fn an_ask_for_earlier_messages_and_its_answer_keep_their_bounds_within_one_frame() {
    let key = |n: u8| RoomKey {
        at_ms: u64::MAX,
        id: [n; 16],
    };
    // THE LARGEST ASK there is packs, on its own and as a call's request through the room's carrier.
    let ask = RoomAsk {
        room: named(&"r".repeat(MAX_ROOM_NAME)).clone(),
        wanted: vec![[7; 16]; MAX_ROOM_WANTED],
        range: Some(RoomRange {
            after: Some(key(1)),
            before: key(2),
        }),
        most: u32::MAX,
    };
    assert_eq!(unpack::<RoomAsk>(&pack(&ask).unwrap()), Ok(ask.clone()));
    let packed = ChatWire::RoomAsk(ask.clone()).pack_call(u64::MAX).unwrap();
    assert_eq!(
        schema::open(Carrier::Room, &packed),
        Ok((ChatWire::RoomAsk(ask.clone()), Some(u64::MAX)))
    );
    println!(
        "SIZE the largest room-ask: {} bytes",
        pack(&ask).unwrap().len()
    );
    // One id more is no ask.
    let mut over = ask.clone();
    over.wanted.push([7; 16]);
    assert!(psio::try_to_pssz(&over).is_err());
    // AN ANSWER: at most 64 lines and 65 notes, whatever their size.
    let answer = |lines: usize, notes: usize, text: &str| RoomAnswer {
        room: named("lobby").clone(),
        notes: vec![pin_note(); notes],
        lines: vec![a_line(text); lines],
        whole: false,
        start: true,
    };
    assert_eq!(
        [(64, 0), (65, 0), (0, 65), (0, 66)]
            .map(|(lines, notes)| { psio::try_to_pssz(&answer(lines, notes, "x")).is_ok() }),
        [true, false, true, false]
    );
    // AND AT MOST MAX_ROOM_ANSWER BYTES. One of exactly so many goes whole in one frame of the room's carrier,
    // the envelope and a call's id around it; one byte more does not pack.
    let sized = |bytes: usize| {
        let mut full = answer(8, 0, &"x".repeat(MAX_ROOM_TEXT));
        let over = psio::to_pssz(&full).len() - bytes;
        full.lines[7] = a_line(&"x".repeat(MAX_ROOM_TEXT - over));
        full
    };
    let full = sized(MAX_ROOM_ANSWER);
    let packed = pack(&full).unwrap();
    let frame = ChatWire::RoomAnswer(full.clone())
        .pack_call(u64::MAX)
        .unwrap();
    assert_eq!(
        (packed.len(), frame.len() <= MAX_FRAME),
        (MAX_ROOM_ANSWER, true)
    );
    assert_eq!(
        schema::open(Carrier::Room, &frame),
        Ok((ChatWire::RoomAnswer(full), Some(u64::MAX)))
    );
    let more = psio::to_pssz(&sized(MAX_ROOM_ANSWER + 1));
    assert_eq!(
        (
            more.len(),
            unpack::<RoomAnswer>(&more),
            ChatWire::wrap("room-answer", more.clone(), None)
        ),
        (
            MAX_ROOM_ANSWER + 1,
            Err(WireError::TooLarge),
            Err(MessageError::TooLarge("room-answer".into()))
        )
    );
}
