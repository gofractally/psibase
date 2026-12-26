//! The query the "shared accounts" page ships (`ui/new/src/queries/shared.graphql`, prepared when the page is
//! built) and what the plugin answers it: the request's bytes and answers of a played session are kept as files
//! beside the page's tests (`ui/new/src/fixtures/`), which make the same request bytes with the page's own tools
//! and read these very answers. A change of the plugin's answers fails here until the files are written again
//! (`PSIO_WRITE_FIXTURES=1`), and the page's tests then run against what the plugin now says.

mod common;

use common::{said, sample, Host, Node, Prepared};
use serde_json::json;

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

/// What the same query is answered as THE PERSON'S OWN COMMANDS reach the chain, beside somebody else's change of
/// the same account. A command of that page is done when one of these answers shows what it did (its `approve`,
/// `reject`, `withdraw`, the two sends and the two proposals): the same kind of files, read by that page's tests.
#[test]
fn the_account_pages_answers_as_the_person_acts() {
    let mut host = Host::start(sample());
    let page = host.open(Prepared::new(WAITING).request());
    host.item(page);

    // She approves what waits in larimerllc: with hers it has its approvals (2 of 3).
    let events = host.node.approve(31, "alice");
    host.block(events);
    kept("waiting.own-approved.answer", &host.item(page).answer);

    // It is sent: nothing waits there.
    let events = host.node.close(31, 2, "");
    host.block(events);
    kept("waiting.gone.answer", &host.item(page).answer);

    // Somebody else proposes there (32).
    let (_, events) = host
        .node
        .propose("larimerllc", "bob", "new desks", &[("tokens", "credit")]);
    host.block(events);
    kept("waiting.other-proposed.answer", &host.item(page).answer);

    // She proposes there herself (33).
    let (_, events) = host
        .node
        .propose("larimerllc", "alice", "the roof", &[("tokens", "credit")]);
    host.block(events);
    kept("waiting.own-proposed.answer", &host.item(page).answer);

    // She rejects the other one: it stays open.
    let events = host.node.reject(32, "alice");
    host.block(events);
    kept("waiting.own-rejected.answer", &host.item(page).answer);

    // A change of control (34), which takes all three: she approves it, and it does not have its approvals.
    let (control, events) = host.node.propose(
        "larimerllc",
        "bob",
        "dave approves too",
        &[("auth-multi", "setRecord")],
    );
    host.block(events);
    host.item(page);
    let events = host.node.approve(control, "alice");
    host.block(events);
    kept("waiting.own-approved-short.answer", &host.item(page).answer);
}

/// A person and an account WHOSE NAMES DO NOT FIT THEIR NUMBERS (long names, gofractally/psibase#2608): the
/// world of that page's own tests of such names. In our-team-of-2026-treasur alice, tkpklnzl and carol approve,
/// and everything takes all three; one proposal of alice's is open, which `also` approved too. The person is
/// tkpklnzl.
const TEAM: &str = "our-team-of-2026-treasur";
const HASHED: &str = "tkpklnzl";

fn team(also: &[&str]) -> Host {
    let mut node = Node::default();
    node.block = 40;
    node.reader = HASHED.to_string();
    node.set_record(TEAM, &[("alice", 3), (HASHED, 3), ("carol", 3)], 3, 3);
    let (id, _) = node.propose(TEAM, "alice", "", &[("auth-multi", "inviteMembers")]);
    for member in also {
        node.approve(id, member);
    }
    Host::start_with(node, HASHED, false)
}

/// What the same query is answered as SUCH A PERSON'S OWN COMMANDS reach the chain. The service says them and
/// the account as the texts of their numbers; the answers name both BY NAME, as the page does, and a command of
/// the page is done by finding the person in them: the same kind of files, read by that page's tests.
#[test]
fn the_account_pages_answers_for_names_that_do_not_fit_their_numbers() {
    assert!(said(TEAM).starts_with('#') && said(HASHED).starts_with('#'));
    let waiting = Prepared::new(WAITING);
    let row = |answer: &[u8]| waiting.read(answer)["data"]["shared"][0].clone();

    // What waits for the person there: alice's proposal, approved by her.
    let mut host = team(&[]);
    let page = host.open(waiting.request());
    kept("waiting.names.answer", &host.item(page).answer);

    // The person approves: two of the three it takes.
    let events = host.node.approve(31, HASHED);
    host.block(events);
    let item = host.item(page);
    assert_eq!(
        (
            &row(&item.answer)["account"],
            &row(&item.answer)["waiting"][0]["approved"]
        ),
        (&json!(TEAM), &json!(["alice", HASHED]))
    );
    kept("waiting.names.own-approved-short.answer", &item.answer);
}

/// The same where THE LAST APPROVAL IS SUCH A PERSON'S (carol approved before): with theirs it has its approvals,
/// and it is sent.
#[test]
fn the_account_pages_answers_for_the_last_approval_of_such_a_person() {
    let waiting = Prepared::new(WAITING);
    let row = |answer: &[u8]| waiting.read(answer)["data"]["shared"][0]["waiting"][0].clone();
    let mut host = team(&["carol"]);
    let page = host.open(waiting.request());
    let item = host.item(page);
    assert_eq!(row(&item.answer)["approved"], json!(["alice", "carol"]));
    kept("waiting.names.last.answer", &item.answer);
    let events = host.node.approve(31, HASHED);
    host.block(events);
    let item = host.item(page);
    assert_eq!(
        (&row(&item.answer)["approved"], &row(&item.answer)["ready"]),
        (&json!(["alice", "carol", HASHED]), &json!(true))
    );
    kept("waiting.names.own-approved.answer", &item.answer);

    // It is sent: nothing waits there.
    let events = host.node.close(31, 2, "");
    host.block(events);
    kept("waiting.names.gone.answer", &host.item(page).answer);
}

/// A PERSON WHO ALONE APPROVES (gofractally/psibase#3031). In workshop pat approves, ray may propose and sam may
/// view: one approval is all anything takes there, a change of the record too. In storeroom pat and ray both
/// approve, and everything takes both. The person is pat. What pat proposes has pat's approval as it is made: in
/// workshop that is all it takes, and it is pat's to send (`sendable`); in storeroom it is not. The page's save
/// says which by the row of the proposal it made: the same kind of files, read by that page's tests.
#[test]
fn the_account_pages_answers_for_a_person_who_alone_approves() {
    use std::collections::BTreeSet;
    let waiting = Prepared::new(WAITING);
    // (What waits, of every account of the person's, as a set: an answer lists accounts by number, which is not
    // the alphabet. Each row: its account, who proposed it, who approved it, how many it takes, whether the
    // person may send it.)
    let rows = |answer: &[u8]| -> BTreeSet<String> {
        waiting.read(answer)["data"]["shared"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|group| {
                group["waiting"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|row| {
                        json!([
                            group["account"],
                            row["proposer"],
                            row["approved"],
                            row["needed"],
                            row["sendable"]
                        ])
                        .to_string()
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    };
    let set = |rows: &[serde_json::Value]| -> BTreeSet<String> {
        rows.iter().map(|row| row.to_string()).collect()
    };
    let change = [("auth-multi", "setRecord")];
    let mut node = Node::default();
    node.block = 40;
    node.reader = "pat".to_string();
    node.set_record("workshop", &[("pat", 3), ("ray", 2), ("sam", 1)], 1, 1);
    node.set_record("storeroom", &[("pat", 3), ("ray", 3)], 2, 2);
    // ray proposes a change of workshop's record (31): ray does not approve, so nobody has approved it.
    node.propose("workshop", "ray", "", &change);
    let mut host = Host::start_with(node, "pat", false);
    let page = host.open(waiting.request());
    host.item(page);

    // pat proposes one there too (32): pat's approval is on it, which is all it takes. ray's is as it was.
    let (_, events) = host.node.propose("workshop", "pat", "", &change);
    host.block(events);
    let item = host.item(page);
    let in_workshop = [
        json!(["workshop", "ray", [], 1, false]),
        json!(["workshop", "pat", ["pat"], 1, true]),
    ];
    assert_eq!(rows(&item.answer), set(&in_workshop));
    kept("waiting.alone.own-proposed.answer", &item.answer);

    // pat proposes a change of storeroom's record (33), which takes ray too: not pat's to send, beside the one
    // in workshop that still is.
    let (_, events) = host.node.propose("storeroom", "pat", "", &change);
    host.block(events);
    let item = host.item(page);
    let mut both = in_workshop.to_vec();
    both.push(json!(["storeroom", "pat", ["pat"], 2, false]));
    assert_eq!(rows(&item.answer), set(&both));
    kept("waiting.alone.other-account.answer", &item.answer);
}
