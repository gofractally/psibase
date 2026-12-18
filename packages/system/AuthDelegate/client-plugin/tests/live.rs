//! What the account's own page watches (`live`): who owns the signed-in
//! account. Against a played host that counts what it is asked; the
//! request's bytes and the answers are kept beside the page's tests
//! (`ui/src/fixtures/`, written again with `PSIO_WRITE_FIXTURES=1`), which
//! make the same request and read these very answers.

mod common;

use common::{Host, Prepared, APP};
use serde_json::json;

const OWNER: &str = include_str!("../../ui/src/queries/owner.graphql");

fn kept(name: &str, bytes: &[u8]) {
    let file = format!(
        "{}/../ui/src/fixtures/{name}.bin",
        env!("CARGO_MANIFEST_DIR")
    );
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(&file, bytes).unwrap();
    }
    assert_eq!(
        std::fs::read(&file).unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)")),
        bytes,
        "{name}: what the plugin says changed; write the file again and run the page's tests"
    );
}

#[test]
fn the_owner_of_the_signed_in_account_is_read_once_when_the_query_is_opened() {
    let mut host = Host::start(
        "cornershop",
        &[("cornershop", "alice"), ("other123", "bob")],
    );
    let owner = Prepared::new(OWNER);
    kept("owner.request", &owner.request());
    let page = host.open(owner.request());
    let item = host.item(page);
    // (Not followed: the service says no event when an owner changes.)
    assert_eq!(
        (item.block, item.pending, item.followed),
        (40, false, false)
    );
    assert_eq!(
        owner.read(&item.answer)["data"],
        json!({"owner": {"account": "cornershop", "owner": "alice"}})
    );
    kept("owner.answer", &item.answer);
    assert_eq!(host.reads.len(), 1);
    assert!(
        host.reads[0].contains("\"cornershop\""),
        "{}",
        host.reads[0]
    );
    // Nothing is read as time passes, and nothing more is said.
    host.owners.insert("cornershop".into(), "bob".into());
    assert!(host.items(page).is_empty());
    assert_eq!(host.reads.len(), 1);
    // A query that is opened then reads, and the one that is open says the same.
    host.block = 47;
    let other = host.open(owner.request());
    assert_eq!(
        owner.read(&host.item(other).answer)["data"]["owner"]["owner"],
        "bob"
    );
    let again = host.item(page);
    assert_eq!(again.block, 47);
    assert_eq!(owner.read(&again.answer)["data"]["owner"]["owner"], "bob");
    assert_eq!(host.reads.len(), 2);
}

#[test]
fn an_account_that_has_no_owner_is_answered_none() {
    let mut host = Host::start("alice", &[("cornershop", "alice")]);
    let owner = Prepared::new(OWNER);
    let page = host.open(owner.request());
    let item = host.item(page);
    assert!(!item.followed);
    assert_eq!(owner.read(&item.answer)["data"], json!({"owner": null}));
    kept("owner.none.answer", &item.answer);
}

#[test]
fn a_live_query_is_for_the_apps_own_view() {
    let mut host = Host::start("cornershop", &[("cornershop", "alice")]);
    let owner = Prepared::new(OWNER);
    for (origin, from) in [
        ("tokens", "tokens/view"),
        (APP, "tokens"),
        ("tokens", "auth-delg/view"),
    ] {
        let request = host.send(origin, from, "live", psio::to_pssz(&(owner.request(),)));
        let refusal = host.refusal(request).expect("a refusal");
        assert!(refusal.contains("own page"), "{origin} {from}: {refusal}");
        assert!(host.items(request).is_empty());
    }
    assert!(host.reads.is_empty());
}
