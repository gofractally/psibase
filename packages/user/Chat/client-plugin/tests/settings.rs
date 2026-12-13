//! The person's settings ("Hide message length"): the default, where they
//! are kept (this device, and one sealed file of Chat's folder in the
//! account's Files, played here by `common`), and what the setting does to
//! what goes by the chain's mailbox. (What goes device to device, and a
//! message that falls back from a channel to the mailbox: `direct.rs`.)

mod common;
use chat_client_plugin::api::{Settings, Space};
use chat_core::wire::{self, Sealed};
use common::*;
use psibase_client_plugin::message::open_envelope;

const MIB: u64 = 1 << 20;
const NO_ROOM: &str = "This setting is kept on this device only for now. Chat has no room in your Files yet: give it room (below), and your other devices will have it too.";

fn settings(peer: &Peer) -> Settings {
    peer.call("settings", ())
}
fn set(peer: &Peer, hide_length: bool) {
    peer.done("set_settings", (Settings { hide_length },));
}
fn note(peer: &Peer) -> String {
    peer.call("settings_note", ())
}
/// The length of what a mail on the chain sealed (the frame: its ciphertext less the AEAD's tag), and its body's.
fn inside(body: &[u8]) -> (usize, usize) {
    let envelope = open_envelope(body).unwrap();
    assert_eq!((envelope.r#type.as_str(), envelope.version), ("mail", 4));
    (
        wire::unpack::<Sealed>(&envelope.body).unwrap().text.len() - 16,
        body.len(),
    )
}
/// The mails the chain has for `user`, oldest first: each one's frame length and stored bytes.
fn kept(world: &World, user: &str) -> Vec<(usize, usize)> {
    world.chain(|chain| {
        chain
            .inbox(user)
            .iter()
            .map(|id| inside(&chain.mails[id].body))
            .collect()
    })
}

fn two() -> (World, Peer, Peer, String) {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = alice.open_dm("bob");
    assert_eq!(bob.open_dm("alice"), conv);
    (world, alice, bob, conv)
}

const SIXTY: &str = "The ferry leaves the north quay at seven; bring the blue one";

#[test]
fn hidden_by_default_every_mail_on_the_chain_is_one_of_a_few_lengths_whatever_it_says() {
    let (world, alice, bob, conv) = two();
    assert_eq!(SIXTY.len(), 60);
    assert_eq!(
        settings(&alice),
        Settings { hide_length: true },
        "on, until the person says otherwise"
    );
    assert_eq!(note(&alice), "");
    // A text of one character and one of sixty: the same bytes on the chain.
    let one = alice.send(&conv, "k");
    alice.send(&conv, SIXTY);
    let mails = kept(&world, "bob");
    assert_eq!(mails.len(), 2);
    assert_eq!(
        (mails[0].0, mails[1].0),
        (256, 256),
        "each is filled up to the first bucket"
    );
    assert_eq!(
        mails[0].1, mails[1].1,
        "and they are the same length as the chain keeps them"
    );
    // Bob reads them: his receipt, and then a reaction of his, are that length too (a kind is not told by its length).
    world.settle(&[&bob]);
    assert_eq!(bob.texts(&conv), ["k", SIXTY]);
    bob.mark_read(&conv);
    world.settle(&[&bob]);
    bob.react(&conv, &one, "+", true);
    world.settle(&[&bob]);
    let his = kept(&world, "alice");
    assert!(his.len() >= 2, "{his:?}");
    assert!(
        his.iter().all(|mail| *mail == mails[0]),
        "{his:?} against a text's {:?}",
        mails[0]
    );
    world.settle(&[&alice, &bob]);
    assert_eq!(alice.line(&conv, &one).state, "read");
}

#[test]
fn with_the_setting_off_a_mail_on_the_chain_takes_only_the_room_it_needs_and_still_opens() {
    let (world, alice, bob, conv) = two();
    set(&alice, false);
    assert_eq!(settings(&alice), Settings { hide_length: false });
    let signs = alice.signs();
    let one = alice.send(&conv, "k");
    // (Sealed twice, filled up for this device and the account's others and as it is for the chain: the vault signed both in ONE call.)
    assert_eq!(
        (alice.signs().0 - signs.0, alice.signs().1 - signs.1),
        (1, 2)
    );
    alice.send(&conv, SIXTY);
    let mails = kept(&world, "bob");
    assert_eq!(
        mails[1].0 - mails[0].0,
        59,
        "sixty characters are 59 bytes more than one: {mails:?}"
    );
    assert_eq!(mails[1].1 - mails[0].1, 59);
    assert!(
        mails[0].0 < 256 && mails[0].0 % 256 != 0,
        "nothing was added: {mails:?}"
    );
    // The one reader takes both; bob's own setting is his own: what HE keeps on the chain is filled up.
    world.settle(&[&bob]);
    assert_eq!(bob.texts(&conv), ["k", SIXTY]);
    bob.mark_read(&conv);
    world.settle(&[&bob]);
    assert!(
        kept(&world, "alice").iter().all(|mail| mail.0 == 256),
        "{:?}",
        kept(&world, "alice")
    );
    world.settle(&[&alice, &bob]);
    assert_eq!(alice.line(&conv, &one).state, "read");
    // Her receipts are as she set, too: bob writes, she reads, and what she owes him is not filled up.
    bob.send(&conv, "and you?");
    world.settle(&[&alice]);
    alice.mark_read(&conv);
    world.settle(&[&alice]);
    let hers = kept(&world, "bob");
    assert!(
        !hers.is_empty() && hers.iter().all(|mail| mail.0 % 256 != 0),
        "{hers:?}"
    );
    // On again: the next is filled up.
    world.settle(&[&alice, &bob]);
    set(&alice, true);
    alice.send(&conv, "k");
    assert_eq!(kept(&world, "bob").last().unwrap().0, 256);
}

#[test]
fn saving_asks_nothing_and_says_why_and_the_setting_holds_on_the_device() {
    let (world, alice, _bob, _conv) = two();
    set(&alice, false);
    // Files was asked how much room there is, and nothing else: no question to the person, no write.
    assert_eq!(
        world.files("alice", |folder| folder.calls.clone()),
        ["app_read", "app_usage"]
    );
    assert_eq!(note(&alice), NO_ROOM);
    assert_eq!(
        alice.call::<_, Space>("space", ()),
        Space {
            granted: false,
            quota: 0,
            used: 0
        }
    );
    // It holds on this device, also after the device is switched on again.
    let alice = world.restart(alice);
    assert_eq!(settings(&alice), Settings { hide_length: false });
    // A device that kept nothing has the default: nothing is in Files.
    let other = Peer::start(&world.chain, "alice", Default::default());
    assert_eq!(other.open().keys, "ready");
    assert_eq!(settings(&other), Settings { hide_length: true });
}

#[test]
fn the_settings_are_one_sealed_file_in_the_accounts_files_that_a_second_device_reads_and_the_newer_holds(
) {
    let (world, alice, _bob, _conv) = two();
    set(&alice, false);
    assert_eq!(note(&alice), NO_ROOM);
    // THE PERSON ASKS for room: Files puts its own question. While it waits, and where the answer is no, a typed failure.
    assert_eq!(alice.try_call::<_, Space>("files_room", ()).unwrap_err(), "files-asked: Files is asking whether Chat may keep files for you. Answer there, then save your settings again.");
    world.files("alice", |folder| folder.answer = Some(0));
    assert_eq!(alice.try_call::<_, Space>("files_room", ()).unwrap_err(), "files-declined: You did not let Chat keep files for you, so it cannot keep your settings there. You can allow it again in Files, under Apps.");
    assert!(world.files("alice", |folder| folder.files.is_empty()));
    // They say yes: what was asked for is 16 MiB (never "unlimited"), and the file is written.
    world.files("alice", |folder| folder.answer = Some(16 * MIB));
    let space: Space = alice.call("files_room", ());
    assert_eq!((space.granted, space.quota), (true, 16 * MIB));
    assert_eq!(
        world.files("alice", |folder| folder.asked_for.clone()),
        [16 * MIB; 3]
    );
    assert_eq!(note(&alice), "");
    let file = world.files("alice", |folder| folder.files["settings"].clone());
    // SEALED: the store key of the account's vault opens it, and its bytes are not the settings.
    let plain = chat_core::store::open_row(
        who("alice").store_key().bytes(),
        "settings-file",
        b"settings",
        &file,
    )
    .unwrap();
    assert!(
        file.len() > plain.len() && !file.windows(plain.len()).any(|window| window == &plain[..])
    );
    assert!(
        chat_core::store::open_row(
            who("bob").store_key().bytes(),
            "settings-file",
            b"settings",
            &file
        )
        .is_err(),
        "nobody else's key opens it"
    );

    // A SECOND DEVICE of the account, which kept nothing, has them at open.
    let second = Peer::start(&world.chain, "alice", Default::default());
    assert_eq!(second.open().keys, "ready");
    assert_eq!(settings(&second), Settings { hide_length: false });
    // It turns the setting on, later: saved with no question (there is room), and the first device has it when it opens again.
    second.wait(60_000);
    set(&second, true);
    assert_eq!(note(&second), "");
    assert_ne!(
        world.files("alice", |folder| folder.files["settings"].clone()),
        file
    );
    assert_eq!(
        settings(&alice),
        Settings { hide_length: false },
        "(until it opens again, what it had)"
    );
    let alice = world.restart(alice);
    assert_eq!(
        settings(&alice),
        Settings { hide_length: true },
        "the newer holds"
    );

    // THE NEWER HOLDS THE OTHER WAY TOO: set here while Files takes nothing (the room was ended), this device's
    // setting is newer than the file and holds when it opens again.
    world.files("alice", |folder| folder.granted = false);
    alice.wait(120_000);
    set(&alice, false);
    assert_eq!(note(&alice), NO_ROOM);
    let alice = world.restart(alice);
    assert_eq!(settings(&alice), Settings { hide_length: false });
    assert_eq!(
        settings(&world.restart(second)),
        Settings { hide_length: true },
        "(the other device has what Files has)"
    );
}

#[test]
fn where_the_room_in_files_is_full_the_failure_is_typed_and_says_how_much_is_missing() {
    let (world, alice, _bob, _conv) = two();
    // Room was given once, and something else of Chat's fills it.
    world.files("alice", |folder| {
        (folder.granted, folder.quota) = (true, 100);
        folder.files.insert("other".into(), vec![0; 90]);
    });
    set(&alice, false);
    let said = note(&alice);
    assert!(said.starts_with("This setting is kept on this device only for now. Chat needs ") && said.ends_with(" bytes more of your Files to keep your settings. Give it more space in Files, then try again."), "{said}");
    // Asked for, it is the typed failure (Files asks nothing where there is a grant: the person goes to Files).
    let refused = alice.try_call::<_, Space>("files_room", ()).unwrap_err();
    assert!(
        refused.starts_with("files-full: Chat needs ")
            && refused.ends_with("Give it more space in Files, then try again."),
        "{refused}"
    );
    assert_eq!(
        world.files("alice", |folder| folder.asked_for.len()),
        0,
        "no question was put"
    );
    assert!(
        world.files("alice", |folder| !folder.files.contains_key("settings")),
        "and nothing was written"
    );
    assert!(
        world.chain(|chain| chain.refused.is_empty()),
        "no transaction was made to be refused"
    );
    assert_eq!(
        settings(&alice),
        Settings { hide_length: false },
        "the setting holds here all the same"
    );
    // With more room it is kept, and the note goes.
    world.files("alice", |folder| folder.quota = MIB);
    set(&alice, false);
    assert_eq!(note(&alice), "");
    assert!(world.files("alice", |folder| folder.files.contains_key("settings")));
}
