//! ChainMail's message schema: every declared type goes round through the
//! envelope, the published document is the file the site serves, and which
//! type rides which carrier.

use mail_core::schema::{self, Carrier, MailWire, MessageSchema, Messages, Refused};
use mail_core::wire::*;

const ID: Id = [7; 16];

fn sealed() -> SealedMail {
    SealedMail { header: Header { suite: SUITE, from: "alice".into(), from_version: 1, slots: vec![Slot { to: "bob".into(), version: 1, boxed: vec![2; 81] }] }, nonce: [1; 12], text: vec![9; 40], sig: vec![3; 64] }
}

/// One of every type an envelope may name, BY ITS NAME: a type added to
/// the schema with no line here fails `every_declared_type_goes_round`.
fn sample(name: &str) -> Option<MailWire> {
    let space = Space { kind: SPACE_ENVELOPES, conv: [0; 16] };
    Some(match name {
        "mail" => MailWire::Mail(sealed()),
        "intro" => MailWire::Intro(sealed()),
        "knock" => MailWire::Knock(Knock { from: "alice".into(), from_version: 1, to: "bob".into(), at_ms: 5, nonce: ID, sig: vec![1; 64] }),
        "welcome" => MailWire::Welcome(Welcome { from: "bob".into(), from_version: 1, to: "alice".into(), nonce: ID, at_ms: 6, sig: vec![1; 64] }),
        "hello" => MailWire::Hello(Hello { account: "alice".into(), version: 1, device: ID, nonce: [1; 32], fp_local: [2; 32], fp_remote: [3; 32], sig: vec![4; 64] }),
        "proof" => MailWire::Proof(Proof { sig: vec![4; 64] }),
        "part" => MailWire::Part(Part { id: ID, index: 1, count: 2, bytes: vec![1, 2, 3] }),
        "ack" => MailWire::Ack(Ack { ids: vec![[8; 32]] }),
        "summary" => MailWire::Summary(Summary { space, count: 3, xor: ID }),
        "have" => MailWire::Have(Have { space, more: true, ids: vec![ID] }),
        "want" => MailWire::Want(Want { space, ids: vec![ID] }),
        "fetched" => MailWire::Fetched(Fetched { space, sent: 2, missing: 1 }),
        "state" => MailWire::State(StateEntries { entries: vec![Entry { key: "star/07".into(), value: vec![1], lamport: 2, device: ID, deleted: false }] }),
        "draft" => MailWire::Draft(DraftRec { id: ID, lamport: 3, device: ID, deleted: false, mail: Mail { subject: "not sent yet".into(), ..Mail::default() } }),
        _ => return None,
    })
}

#[test]
fn every_declared_type_goes_round() {
    let document = MailWire::schema();
    assert_eq!((document.app.as_str(), document.version), ("mail", 1));
    for declared in MailWire::declared().iter().filter(|declared| declared.inside.is_empty()) {
        let message = sample(declared.name).unwrap_or_else(|| panic!("no sample of `{}`", declared.name));
        let packed = schema::pack(&message).unwrap();
        let (back, id) = MailWire::open_with_id(&packed).unwrap();
        assert_eq!((back, id), (message, None), "{}", declared.name);
    }
}

#[test]
fn the_published_document_is_the_sites_file() {
    let published = schema::published();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../site-settings/message-schema");
    if std::env::var_os("UPDATE_SCHEMA").is_some() {
        std::fs::write(path, &published).unwrap();
    }
    let file = std::fs::read(path).expect("site-settings/message-schema (UPDATE_SCHEMA=1 writes it)");
    assert!(file == published, "a message type changed and the published file did not: UPDATE_SCHEMA=1 cargo test -p mail-core --test schema");
    let document: MessageSchema = psio::from_pssz(&published).unwrap();
    let names: Vec<&str> = document.messages.iter().map(|m| m.name.as_str()).collect();
    assert!(names.contains(&"mail") && names.contains(&"message") && names.contains(&"knock"));
    let of = |name: &str| document.messages.iter().find(|m| m.name == name).unwrap();
    assert!(of("mail").sealed && of("intro").sealed && !of("knock").sealed && !of("hello").sealed);
    assert_eq!((of("message").inside.as_str(), of("introduction").inside.as_str()), ("mail", "intro"));
    assert_eq!(document.calls.len(), 3);
}

#[test]
fn each_carrier_takes_only_what_may_ride_it() {
    let takes = |carrier: Carrier, name: &str| carrier.takes(&sample(name).unwrap());
    for name in ["mail"] {
        assert!(takes(Carrier::Mailbox, name));
    }
    for name in ["intro", "knock", "hello", "state", "draft", "ack", "part", "summary"] {
        assert!(!takes(Carrier::Mailbox, name), "{name} is never kept in a mailbox");
    }
    for name in ["state", "draft", "summary", "have", "want", "fetched"] {
        assert!(!takes(Carrier::Peer, name) && !takes(Carrier::Channel, name), "{name} is for one's own devices only");
        assert!(takes(Carrier::Own, name));
    }
    assert!(takes(Carrier::Peer, "knock") && takes(Carrier::Peer, "welcome") && takes(Carrier::Peer, "intro") && !takes(Carrier::Peer, "mail"));
    assert!(takes(Carrier::Channel, "mail") && takes(Carrier::Channel, "hello") && takes(Carrier::Channel, "ack"));

    let state = schema::pack(&sample("state").unwrap()).unwrap();
    assert_eq!(schema::open(Carrier::Channel, &state, false).unwrap_err(), Refused::WrongCarrier("state"));
    assert!(schema::open(Carrier::Own, &state, false).is_ok());
    // A sealed type sent clear is no envelope of this schema.
    let mut envelope: psibase_client_plugin::message::MessageEnvelope = psio::from_pssz(&schema::pack(&sample("mail").unwrap()).unwrap()).unwrap();
    envelope.sealed = false;
    assert!(matches!(schema::open(Carrier::Mailbox, &psio::to_pssz(&envelope), false), Err(Refused::Message(_))));
    // Another app's envelope.
    envelope.sealed = true;
    envelope.app = "chat".into();
    assert!(matches!(schema::open(Carrier::Mailbox, &psio::to_pssz(&envelope), false), Err(Refused::Message(_))));
    // One frame's bound, and a whole put together from parts.
    let big = schema::pack(&MailWire::Mail(SealedMail { text: vec![0; 100_000], ..sealed() })).unwrap();
    assert_eq!(schema::open(Carrier::Channel, &big, false).unwrap_err(), Refused::TooLarge);
    assert!(schema::open(Carrier::Channel, &big, true).is_ok());
    assert_eq!(schema::open(Carrier::Mailbox, &big, false).unwrap_err(), Refused::TooLarge);
}
