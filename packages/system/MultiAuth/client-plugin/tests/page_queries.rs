//! The query the "shared accounts" page ships (`ui/new/src/queries/shared.graphql`, prepared when the page is
//! built) and what the plugin answers it: the request's bytes and answers of a played session are kept as files
//! beside the page's tests (`ui/new/src/fixtures/`), which make the same request bytes with the page's own tools
//! and read these very answers. A change of the plugin's answers fails here until the files are written again
//! (`PSIO_WRITE_FIXTURES=1`), and the page's tests then run against what the plugin now says.

mod common;

use common::{sample, Host, Prepared};

const SHARED: &str = include_str!("../../ui/new/src/queries/shared.graphql");

fn kept(name: &str, bytes: &[u8]) {
    let file = format!(
        "{}/../ui/new/src/fixtures/{name}.bin",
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
fn the_pages_query_and_its_answers() {
    let mut node = sample();
    let (own, _) = node.propose(
        "larimerllc",
        "alice",
        "",
        &[("tokens", "credit"), ("invite", "send")],
    );
    node.set_record("famtrust", &[("alice", 1), ("bob", 3), ("carol", 3)], 2, 2);
    // What has its approvals: her own proposal, which bob approves too (hers
    // to send), and one of the account she only views (not hers to send).
    node.approve(own, "bob");
    let (roof, _) = node.propose("famtrust", "bob", "the roof", &[("tokens", "credit")]);
    node.approve(roof, "carol");
    // Somebody is invited to an account of hers; and she is invited to one she is not in.
    node.invite_members("larimerllc", &[("erin", 3)], "bob");
    node.set_record("bookclub", &[("bob", 3), ("carol", 3), ("dave", 1)], 2, 2);
    node.invite_members("bookclub", &[("alice", 3)], "carol");
    let mut host = Host::start(node);
    let shared = Prepared::new(SHARED);
    kept("shared.request", &shared.request());
    let page = host.open(shared.request());
    let item = host.item(page);
    assert!(!item.pending);
    assert!(item.followed);
    kept("shared.answer", &item.answer);

    // The person approves, and the chain has not said so yet.
    host.hold_transactions = true;
    host.approve(31);
    let item = host.item(page);
    assert!(item.pending);
    kept("shared.pending.answer", &item.answer);

    // The chain refuses; then the events are no longer followed.
    host.refused("it has expired");
    host.item(page);
    host.hold_subscriptions = true;
    host.end_subscription(psibase_client_plugin::kind::LOST);
    let item = host.items(page).pop().unwrap();
    assert!(!item.followed);
    kept("shared.unfollowed.answer", &item.answer);
}

/// The query the page of ONE shared account ships (`ui/new/src/queries/waiting.graphql`, prepared when its hooks
/// are built: `onWaitingChanged`), and what the plugin answers it as OTHER people act: the same kind of files,
/// read by that page's tests.
const WAITING: &str = include_str!("../../ui/new/src/queries/waiting.graphql");

#[test]
fn the_account_pages_query_and_its_answers() {
    // alice approves in larimerllc, where a proposal of bob's is open, and only views famtrust.
    let mut node = sample();
    node.set_record("famtrust", &[("alice", 1), ("bob", 3), ("carol", 3)], 2, 2);
    let mut host = Host::start(node);
    let waiting = Prepared::new(WAITING);
    kept("waiting.request", &waiting.request());
    let page = host.open(waiting.request());
    let item = host.item(page);
    assert!(!item.pending);
    assert!(item.followed);
    kept("waiting.answer", &item.answer);

    // Somebody else rejects what waits in larimerllc: it stays open, and only who rejected it differs.
    let events = host.node.reject(31, "carol");
    host.block(events);
    kept("waiting.rejected.answer", &host.item(page).answer);

    // The same member approves it after all: it has its approvals.
    let events = host.node.approve(31, "carol");
    host.block(events);
    kept("waiting.approved.answer", &host.item(page).answer);

    // Something is proposed in ANOTHER account of hers: what waits in larimerllc is as it was.
    let (_, events) = host
        .node
        .propose("famtrust", "bob", "the roof", &[("tokens", "credit")]);
    host.block(events);
    kept("waiting.other.answer", &host.item(page).answer);

    // The events are no longer followed.
    host.hold_subscriptions = true;
    host.end_subscription(psibase_client_plugin::kind::LOST);
    let item = host.items(page).pop().unwrap();
    assert!(!item.followed);
    kept("waiting.unfollowed.answer", &item.answer);
}
