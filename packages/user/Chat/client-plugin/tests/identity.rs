//! Identity: the seed, the chain's key row, and who the plugin answers.

mod common;
use chat_core::Identity;
use common::*;
use psibase_client_plugin::store::Store;

#[test]
fn unlock_derives_the_keys_and_publish_sets_the_chains_row_in_one_transaction() {
    let world = World::new();
    let alice = Peer::start(&world.chain, "alice", Store::default());
    let before = alice.status();
    assert!(
        !before.unlocked && !before.published && before.device.is_empty(),
        "{before:?}"
    );
    assert!(
        alice.call::<_, bool>("make_seed_needed", ()),
        "no key row: a view makes a seed"
    );
    assert!(alice
        .try_call::<_, common::Status>("unlock", (vec![1u8; 31],))
        .unwrap_err()
        .contains("32 bytes"));

    let unlocked = alice.unlock();
    assert!(
        unlocked.unlocked && !unlocked.published && !unlocked.mismatch && unlocked.key_version == 0,
        "{unlocked:?}"
    );
    assert_eq!(
        unlocked.device.len(),
        32,
        "a device id is made at the first unlock"
    );
    assert_eq!(alice.transactions(), 0, "unlocking publishes nothing");

    let published = alice.publish();
    assert!(
        published.published && !published.mismatch && published.key_version == 1,
        "{published:?}"
    );
    // The row is the keys HKDF gives for this seed on this chain.
    let keys = Identity::from_seed(
        &seed("alice").try_into().unwrap(),
        &psio::hex::from_hex(CHAIN_ID).unwrap(),
    )
    .public();
    let row = world.chain(|chain| chain.keys[&account("alice")].clone());
    assert_eq!(row, (1, keys.enc.to_vec(), keys.sign.to_vec()));
    assert_eq!(
        world.chain(|chain| chain.applied_by("alice")),
        [["setKeys"]]
    );
    assert!(!alice.call::<_, bool>("make_seed_needed", ()));

    // Publishing again does nothing: the row is this seed's already.
    assert_eq!(alice.publish().key_version, 1);
    assert_eq!(alice.transactions(), 1);

    // The same device again: the same id, the same keys, published.
    let device = published.device.clone();
    let alice = world.restart(alice);
    let again = alice.status();
    assert!(
        again.published && again.key_version == 1 && again.device == device,
        "{again:?}"
    );
}

#[test]
fn a_row_of_another_seed_is_a_mismatch_and_is_not_published_over_by_itself() {
    let world = World::new();
    let first = world.member("alice");
    // Another device of alice that has ANOTHER seed (it made one of its own).
    let second = Peer::start(&world.chain, "alice", Store::default());
    let status: common::Status = second.call("unlock", (vec![9u8; 32],));
    assert!(
        status.unlocked && status.mismatch && !status.published && status.key_version == 1,
        "{status:?}"
    );
    world.member("bob");
    world.settle(&[&first, &second]);
    assert_eq!(
        world.chain(|chain| chain.applied_by("alice").len()),
        1,
        "nothing was published over the row"
    );
    // Nothing is sent as an identity the chain does not vouch for.
    let refused = second
        .try_call::<_, String>("open_dm", ("bob".to_string(),))
        .and_then(|conv| second.try_send(&conv, "hello"));
    assert!(refused
        .unwrap_err()
        .contains("publish your chat keys first"));

    // The user says "use this device's key": the version rises, and the first device learns that it is out.
    let now: common::Status = second.call("publish_keys", ());
    assert!(
        now.published && !now.mismatch && now.key_version == 2,
        "{now:?}"
    );
    world.settle(&[&first, &second]);
    let other = first.status();
    assert!(
        other.mismatch && !other.published && other.key_version == 2,
        "{other:?}"
    );
    assert!(first.on(|host| host.heard("status")) > 0);
}

#[test]
fn the_seeds_file_is_read_and_written_through_files() {
    let world = World::new();
    let alice = Peer::start(&world.chain, "alice", Store::default());
    assert_eq!(alice.call::<_, Option<Vec<u8>>>("settings_read", ()), None);
    alice.done("settings_write", (vec![5u8; 80],));
    assert_eq!(
        alice.call::<_, Option<Vec<u8>>>("settings_read", ()),
        Some(vec![5u8; 80])
    );
    assert_eq!(
        alice.on(|host| host.files.keys().cloned().collect::<Vec<_>>()),
        ["identity"]
    );
    assert!(alice
        .try_done("settings_write", (vec![5u8; 5000],))
        .is_err());
}

#[test]
fn only_the_apps_own_view_is_answered_and_what_is_not_built_says_so() {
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
    for (method, body) in [
        ("typing", psio::to_pssz(&(String::new(), true))),
        ("rtc_closed", psio::to_pssz(&(String::new(),))),
        ("call_start", psio::to_pssz(&(String::new(), true))),
        ("intro_state", psio::to_pssz(&(true,))),
    ] {
        assert_eq!(
            alice.on(move |host| host.raw(method, body)).unwrap_err(),
            "not built yet",
            "{method}"
        );
    }
}
