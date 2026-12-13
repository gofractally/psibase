//! The account's keys in Chat: its key roots on the chain, its vault on
//! the device, and what the plugin answers of them. No key is made here,
//! none is kept, and the user is asked nothing.

mod common;
use chat_core::schema::{self, ChatWire};
use chat_core::wire::{Body, Message, Text};
use common::*;
use psibase_client_plugin::message::MessageEnvelope;
use psibase_client_plugin::store::Store;

type Connection = psibase_client_plugin::Connection<ConvLine>;

fn conversations(peer: &Peer) -> Result<Connection, String> {
    peer.try_call("conversations", (psibase_client_plugin::Page::first(5),))
}

/// A text of `by` for `to` in their conversation, sealed outside any device.
fn mail(by: &Who, to: &str, id: u8, text: &str) -> Vec<u8> {
    let message = Message {
        id: [id; 16],
        conv: chat_core::conv::dm(by.account, account(to)),
        sent_ms: 1_700_000_000_000,
        body: Body::Text(Text {
            text: text.to_string(),
            ..Text::default()
        }),
    };
    schema::pack(&ChatWire::Mail(
        vault::seal(by, &[who(to).pin()], &message, &[id; 64]).unwrap(),
    ))
    .unwrap()
}

#[test]
fn opening_asks_the_vault_once_publishes_nothing_and_is_the_same_on_the_device_again() {
    let world = World::new();
    world.sign_in("alice");
    let alice = Peer::start(&world.chain, "alice", Store::default());
    let before = alice.status();
    assert!(
        before.keys.is_empty() && before.key_version == 0 && before.device.is_empty(),
        "{before:?}"
    );
    assert!(
        conversations(&alice).unwrap_err().contains("not open"),
        "nothing is answered before Chat is open"
    );

    let open = alice.open();
    assert_eq!(
        (open.keys.as_str(), open.key_version),
        ("ready", 1),
        "{open:?}"
    );
    assert_eq!(
        open.device.len(),
        32,
        "a device id is made at the first opening"
    );
    assert_eq!(
        alice.transactions(),
        0,
        "opening publishes nothing: the platform published the roots at sign-in"
    );
    assert_eq!(
        (alice.secrets(), alice.decaps(), alice.signs()),
        (vec![b"chat/store/1".to_vec()], (0, 0), (0, 0)),
        "ONE question to the vault: the store key"
    );
    // Open already: the vault is not asked again.
    assert_eq!(alice.open().keys, "ready");
    assert_eq!(alice.secrets().len(), 1);

    // The same device again: the same id, the same keys.
    let device = open.device.clone();
    let alice = world.restart(alice);
    let again = alice.status();
    assert!(
        again.keys == "ready" && again.key_version == 1 && again.device == device,
        "{again:?}"
    );
    assert_eq!(alice.transactions(), 0);
}

#[test]
fn an_account_whose_roots_are_not_on_the_chain_yet_waits_and_opens_when_they_are() {
    let world = World::new();
    world.account("alice");
    let alice = Peer::start(&world.chain, "alice", Store::default());
    let open = alice.open();
    assert_eq!(
        (open.keys.as_str(), open.key_version),
        ("pending", 0),
        "{open:?}"
    );
    assert!(
        alice.secrets().is_empty(),
        "the vault is not asked while nobody could seal to the account"
    );
    assert!(conversations(&alice).is_err());
    // The platform publishes them (it does so a moment after sign-in): the next `open` is ready.
    world.sign_in("alice");
    assert_eq!(alice.open().keys, "ready");
    assert!(conversations(&alice).is_ok());
    assert_eq!(alice.transactions(), 0);
}

#[test]
fn what_the_vault_refuses_is_a_state_with_a_name_and_nothing_is_answered_in_it() {
    for (vault, state) in [
        (Vault::Locked, "locked"),
        (Vault::Apart, "apart"),
        (Vault::Open([9; 32]), "other-passkey"),
    ] {
        let world = World::new();
        world.sign_in("alice");
        let alice = Peer::start(&world.chain, "alice", Store::default());
        alice.on(move |host| host.vault = vault);
        let open = alice.open();
        assert_eq!(open.keys, state, "{open:?}");
        assert!(
            open.device.is_empty(),
            "nothing of the device's store is read or made: {open:?}"
        );
        assert_eq!(alice.status().keys, state);
        assert!(conversations(&alice).is_err(), "{state}");
        assert!(
            alice
                .try_call::<_, String>("open_dm", ("bob".to_string(),))
                .is_err(),
            "{state}"
        );
        // The vault opens with the account's passkey: Chat opens, with nothing asked of the user by Chat.
        alice.on(|host| host.vault = Vault::Open(secret("alice")));
        assert_eq!(alice.open().keys, "ready");
        assert_eq!(alice.transactions(), 0);
    }
}

#[test]
fn a_vault_that_locks_while_chat_is_open_closes_it_and_what_was_kept_is_there_when_it_opens_again()
{
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = alice.open_dm("bob");
    alice.send(&conv, "before");
    world.settle(&[&bob, &alice]);
    assert_eq!(bob.texts(&conv), ["before"]);
    bob.take_events();

    // Bob's vault locks; mail comes.
    bob.on(|host| host.vault = Vault::Locked);
    alice.send(&conv, "while it was locked");
    world.settle(&[&bob, &alice]);
    assert_eq!(bob.status().keys, "locked");
    assert!(bob.heard("status") > 0, "the page is told");
    assert!(
        conversations(&bob).is_err(),
        "nothing is answered from memory: it was dropped with the store key"
    );
    assert_eq!(
        world.chain(|chain| chain.mails.len()),
        1,
        "what could not be opened is not acknowledged"
    );
    assert!(bob.try_send(&conv, "no").is_err());

    // It opens again: the store is as it was, and the mail that waited is read.
    bob.on(|host| host.vault = Vault::Open(secret("bob")));
    assert_eq!(bob.open().keys, "ready");
    world.settle(&[&bob, &alice]);
    assert_eq!(bob.texts(&conv), ["before", "while it was locked"]);
    assert!(world.chain(|chain| chain.mails.is_empty()));
}

#[test]
fn a_page_of_the_inbox_is_one_question_to_the_vault_and_its_receipts_one_signing() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = alice.open_dm("bob");
    bob.open_dm("alice");
    alice.send(&conv, "first");
    world.settle(&[&bob, &alice]);
    let kept = bob.stop();
    for at in 0..12 {
        alice.send(&conv, &format!("message {at}"));
    }
    let bob = Peer::start(&world.chain, "bob", kept);
    assert_eq!(bob.open().keys, "ready");
    world.settle(&[&bob]);
    assert_eq!(bob.texts(&conv).len(), 13);
    assert_eq!(
        world.chain(|chain| chain.mails.len()),
        1,
        "twelve acknowledged, and one mail of receipts sent"
    );
    let (decaps, signs) = (bob.decaps(), bob.signs());
    assert_eq!(
        decaps,
        (1, 12),
        "ONE call for the twelve envelopes of the page"
    );
    assert_eq!(bob.secrets().len(), 1, "and the store key, once");
    assert_eq!(
        signs.0, 1,
        "their receipts are signed in one call: {signs:?}"
    );
}

/// The envelope of the suite before this one, as the build before sealed it.
#[derive(psio::PsszPack, psio::PsszUnpack, Clone)]
struct OldSlot {
    to: u64,
    version: u32,
    wrapped: [u8; 48],
}
#[derive(psio::PsszPack, psio::PsszUnpack, Clone)]
struct OldSealed {
    suite: u8,
    from: u64,
    from_version: u32,
    eph: [u8; 33],
    #[psio(max = 40)]
    slots: Vec<OldSlot>,
    nonce: [u8; 12],
    #[psio(max = 262144)]
    text: Vec<u8>,
    sig: [u8; 64],
}

#[test]
fn mail_of_the_build_before_and_mail_nobody_signed_are_dropped_and_acknowledged_and_the_vault_is_not_asked(
) {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = alice.open_dm("bob");
    alice.send(&conv, "of this build");
    world.settle(&[&bob, &alice]);
    let asked = bob.decaps();

    // MAIL THE BUILD BEFORE SEALED, still in the mailbox (under either envelope version).
    let old = OldSealed {
        suite: 1,
        from: account("alice"),
        from_version: 1,
        eph: who("alice").pin().enc,
        slots: vec![OldSlot {
            to: account("bob"),
            version: 1,
            wrapped: [7; 48],
        }],
        nonce: [1; 12],
        text: vec![9; 64],
        sig: [3; 64],
    };
    for version in [1u32, 2] {
        let body = psio::to_pssz(&MessageEnvelope {
            app: "chat".into(),
            r#type: "mail".into(),
            version,
            sealed: true,
            body: psio::to_pssz(&old),
            id: None,
        });
        world.chain(|chain| {
            chain
                .send(account("alice"), vec![account("bob")], body)
                .unwrap()
        });
    }
    // MAIL THAT SAYS IT IS ALICE'S and is signed by somebody else's vault; and mail that names a version of
    // her roots that the chain does not have.
    let mallory = Who::of(account("mallory"), 1, secret("mallory"), chain_id());
    world.chain(|chain| {
        chain
            .send(
                account("alice"),
                vec![account("bob")],
                mail(&mallory.claiming(account("alice"), 1), "bob", 7, "not hers"),
            )
            .unwrap()
    });
    world.chain(|chain| {
        chain
            .send(
                account("alice"),
                vec![account("bob")],
                mail(&who("alice").at_version(5), "bob", 8, "not yet"),
            )
            .unwrap()
    });
    world.settle(&[&bob, &alice]);

    assert_eq!(bob.texts(&conv), ["of this build"]);
    assert_eq!(
        bob.decaps(),
        asked,
        "the vault is asked for nothing of an envelope that did not verify"
    );
    assert!(
        world.chain(|chain| chain.mails.is_empty()),
        "all four were acknowledged: they cost their sender no more"
    );

    // What she really sends is read.
    world.chain(|chain| {
        chain
            .send(
                account("alice"),
                vec![account("bob")],
                mail(&who("alice"), "bob", 9, "hers"),
            )
            .unwrap()
    });
    world.settle(&[&bob, &alice]);
    assert_eq!(bob.texts(&conv).len(), 2);
    assert!(bob.texts(&conv).contains(&"hers".to_string()));
    assert_eq!(bob.decaps(), (asked.0 + 1, asked.1 + 1));
}

#[test]
fn only_the_apps_own_view_is_answered() {
    let world = World::new();
    let alice = world.member("alice");
    let said = alice.on(|host| host.raw_from("forum", "forum", "status", psio::to_pssz(&())));
    let said = said.unwrap_err();
    assert!(said.contains("own view"), "{said}");
    let said = alice.on(|host| {
        host.raw_from(
            "forum",
            "forum",
            "conversations",
            psio::to_pssz(&(psibase_client_plugin::Page::first(5),)),
        )
    });
    let said = said.unwrap_err();
    assert!(said.contains("own view"), "{said}");
    // The landing page gets the card, and nothing else.
    let card = alice
        .on(|host| host.raw_from("www", "www", "card", psio::to_pssz(&())))
        .unwrap();
    assert_eq!(
        psio::from_pssz::<psibase_client_plugin::card::Card>(&card)
            .unwrap()
            .title,
        "Chat"
    );
    // (Calls: tests/calls.rs. Another app's view is not answered there either.)
    let said = alice
        .on(|host| host.raw_from("forum", "forum", "calls", psio::to_pssz(&())))
        .unwrap_err();
    assert!(said.contains("own view"), "{said}");
}
