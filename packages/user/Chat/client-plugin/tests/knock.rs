//! An account with no chat key cannot be sealed to: what is written for it
//! waits on the writer's device, and the account is sent ONE thing, a
//! `knock`: clear, signed, with no content. Never anything sealed to
//! another key, and nothing to the chain's mailbox.

mod common;

use chat_client_api::PeerOut;
use chat_core::schema::{self, Carrier, ChatWire};
use chat_core::wire::{Knock, KnockSigned};
use common::*;
use psibase_client_plugin::message::{open_envelope, MessageEnvelope};
use serde_json::json;

const INSTANCE: &str = "00000000000000a1";

fn knocks_out(peer: &Peer) -> Vec<PeerOut> {
    peer.call("knocks_out", ())
}
/// Who knocked at the account, as the query `knocks` says it now.
fn knocks(peer: &Peer) -> Vec<String> {
    peer.answer("{ knocks }")["data"]["knocks"]
        .as_array()
        .expect("the knocks")
        .iter()
        .map(|from| from.as_str().expect("an account").to_string())
        .collect()
}
fn peer_in(peer: &Peer, from: &str, bytes: &[u8]) {
    peer.done(
        "peer_in",
        (from.to_string(), INSTANCE.to_string(), bytes.to_vec()),
    );
}
/// What the plugin asked its page to send through `dock.peer`.
fn peer_sends(peer: &Peer) -> Vec<(String, String, Vec<u8>)> {
    peer.on(|host| {
        host.events
            .iter()
            .filter(|(name, _)| name == "peer_send")
            .map(|(_, body)| psio::from_pssz::<(String, String, Vec<u8>)>(body).unwrap())
            .collect()
    })
}

#[test]
fn a_recipient_without_a_key_gets_only_a_clear_knock_once_and_nothing_is_sealed_or_mailed() {
    let world = World::new();
    let alice = world.member("alice");
    world.account("dave");
    let conv = alice.open_dm("dave");
    let id = alice.send(&conv, "the secret plan");
    assert_eq!(alice.line(&conv, &id).state, "waiting");
    assert_eq!(alice.heard("knock_wanted"), 1);

    // THE ONLY THING THAT LEAVES for dave: one knock.
    let out = knocks_out(&alice);
    assert_eq!(out.len(), 1);
    assert_eq!((out[0].to.as_str(), out[0].instance.as_str()), ("dave", ""));
    let header = open_envelope(&out[0].bytes).unwrap();
    assert_eq!(
        (header.app.as_str(), header.r#type.as_str(), header.sealed),
        ("chat", "knock", false)
    );
    assert!(
        header.id.is_some(),
        "a knock is the request of the call `knock`"
    );
    // NO CONTENT: who, to whom, when, a nonce, a signature; nothing of what was written.
    let knock: Knock = psio::from_pssz(&header.body).unwrap();
    assert_eq!(
        (knock.knock.from, knock.knock.to, knock.knock.from_version),
        (account("alice"), account("dave"), 1)
    );
    assert_eq!(
        header.body.len(),
        psio::to_pssz(&KnockSigned::default()).len() + 64
    );
    assert!(!out[0].bytes.windows(6).any(|w| w == b"secret"));
    // NOTHING WAS SEALED TO ANY KEY and nothing went to the mailbox: no mail on the chain, no transaction of a send.
    assert!(world.chain(|chain| chain.mails.is_empty()));
    assert!(alice
        .applied()
        .iter()
        .flatten()
        .all(|method| method != "send"));
    // The mailbox would not take it either: it keeps sealed mail only.
    assert!(matches!(
        schema::open(Carrier::Mailbox, &out[0].bytes),
        Err(schema::Refused::WrongCarrier("knock"))
    ));

    // Until the page says the node took it, it is the same knock; after, there is none: ONE per (sender, recipient).
    assert_eq!(knocks_out(&alice), out);
    alice.done("knock_sent", ("dave".to_string(),));
    assert_eq!(knocks_out(&alice), []);
    alice.send(&conv, "and another thing");
    assert_eq!(knocks_out(&alice), []);
    // On this account's device as it starts again, too: the state map kept it.
    let alice = world.restart(alice);
    assert_eq!(knocks_out(&alice), []);
    assert!(world.chain(|chain| chain.mails.is_empty()));
}

#[test]
fn a_knock_tells_an_account_with_no_key_who_wants_to_write_and_a_welcome_releases_what_waited() {
    let world = World::new();
    let alice = world.member("alice");
    world.account("dave");
    let conv = alice.open_dm("dave");
    let id = alice.send(&conv, "hello dave");
    let knock = knocks_out(&alice).remove(0).bytes;
    alice.done("knock_sent", ("dave".to_string(),));

    // DAVE HAS NEVER OPENED CHAT: no seed opened here, no key. He is told who, and there is nothing else to tell.
    let dave = Peer::start(
        &world.chain,
        "dave",
        psibase_client_plugin::store::Store::default(),
    );
    // (His view has the query open, and it says that nobody knocked.)
    let told = dave.ask("{ knocks }");
    assert_eq!(dave.said(&told), [json!({"data": {"knocks": []}})]);
    peer_in(&dave, "alice", &knock);
    assert_eq!(dave.said(&told), [json!({"data": {"knocks": ["alice"]}})]);
    // (Again: still one.)
    peer_in(&dave, "alice", &knock);
    assert_eq!(knocks(&dave), ["alice"]);
    // He has no key: he answers nothing.
    assert_eq!(peer_sends(&dave), []);

    // WHAT IS NOT A KNOCK OF ITS SENDER'S IS DROPPED: said to be from carol; changed; for somebody else; not an
    // envelope; a sealed type sent clear; a type that does not ride the introducer.
    let carol = world.member("carol");
    world.account("erin");
    let erin = Peer::start(
        &world.chain,
        "erin",
        psibase_client_plugin::store::Store::default(),
    );
    peer_in(&erin, "carol", &knock);
    peer_in(&erin, "alice", &knock);
    let mut header = open_envelope(&knock).unwrap();
    let last = header.body.len() - 70;
    header.body[last] ^= 1;
    let changed = psio::to_pssz(&header);
    let dave2 = Peer::start(
        &world.chain,
        "dave",
        psibase_client_plugin::store::Store::default(),
    );
    peer_in(&dave2, "alice", &changed);
    peer_in(&dave2, "alice", b"not an envelope");
    peer_in(
        &dave2,
        "alice",
        &psio::to_pssz(&MessageEnvelope {
            r#type: "mail".into(),
            ..open_envelope(&knock).unwrap()
        }),
    );
    peer_in(
        &dave2,
        "alice",
        &psio::to_pssz(&MessageEnvelope {
            sealed: true,
            ..open_envelope(&knock).unwrap()
        }),
    );
    peer_in(
        &dave2,
        "alice",
        &schema::pack(&ChatWire::Typing(chat_core::wire::Typing {
            conv: [0; 16],
            on: true,
        }))
        .unwrap(),
    );
    assert_eq!((knocks(&erin), knocks(&dave2)), (vec![], vec![]));
    drop(carol);

    // DAVE OPENS CHAT (his key is on the chain now) and the knock comes again: he answers a welcome, to the
    // instance that knocked.
    assert!(dave.unlock().unlocked);
    assert!(dave.publish().published);
    peer_in(&dave, "alice", &knock);
    let sends = peer_sends(&dave);
    assert_eq!(sends.len(), 1);
    assert_eq!(
        (sends[0].0.as_str(), sends[0].1.as_str()),
        ("alice", INSTANCE)
    );
    let welcome = open_envelope(&sends[0].2).unwrap();
    assert_eq!(
        (welcome.r#type.as_str(), welcome.sealed, welcome.id),
        ("welcome", false, open_envelope(&knock).unwrap().id)
    );

    // ALICE takes the welcome: the CHAIN's row is pinned, and what waited is sealed to it and goes.
    assert_eq!(alice.line(&conv, &id).state, "waiting");
    // (A welcome that is not dave's, or answers another knock, does nothing.)
    peer_in(&alice, "carol", &sends[0].2);
    assert_eq!(alice.line(&conv, &id).state, "waiting");
    peer_in(&alice, "dave", &sends[0].2);
    assert_ne!(alice.line(&conv, &id).state, "waiting");
    world.settle(&[&alice, &dave]);
    let theirs = dave.open_dm("alice");
    assert_eq!(dave.texts(&theirs), ["hello dave"]);
    // What went to the mailbox was sealed mail in its envelope, to dave's pinned key.
    assert!(alice
        .applied()
        .iter()
        .flatten()
        .any(|method| method == "send"));
}
