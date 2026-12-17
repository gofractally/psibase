//! How the Profiles plugin keeps what it holds as the chain has it.
//!
//! FOLLOWED: the service says every change of a profile to everybody; an
//! event for a row the plugin holds replaces that row's parts and the open
//! queries are answered again, with no read; an event for any other
//! account is dropped.
//!
//! NOT FOLLOWED (the node has no place for another subscriber; the
//! subscription was lost): every answer says so, NOTHING is read as time
//! passes, a query reads what it selects when it is opened, and what the
//! open queries select is read once after a change of the user's own was
//! applied. When following begins again, what is held is read once.
//!
//! No node and no broker: a host is played here, and it counts what it is
//! asked to read.

mod common;

use common::{changed, changed_by, Host, Prepared, VIEW};
use profiles_client_plugin::api::Words;
use psibase_client_plugin::kind;
use psibase_client_plugin::rt::testing as broker;
use serde_json::{json, Value};

const ME: &str = "{ me { displayName bio picture pictureBlock provider } }";
const PEOPLE: &str =
    "query($accounts: [String!]!) { profiles(accounts: $accounts) { account displayName bio picture pictureBlock } }";

fn accounts(names: &[&str]) -> String {
    json!({ "accounts": names }).to_string()
}

fn save(host: &mut Host, name: &str, bio: &str) -> u64 {
    host.send(
        "profiles",
        VIEW,
        "save",
        psio::to_pssz(&(
            Some(Words {
                display_name: name.to_string(),
                bio: bio.to_string(),
            }),
            None::<String>,
        )),
    )
}

/// The node is full: it answers the subscription's query and ends it.
fn no_place(host: &mut Host) {
    host.answer_subscription();
    host.end_subscription(kind::NO_PLACE);
}

#[test]
fn an_event_for_a_row_that_is_held_answers_the_open_query_again_and_nothing_is_read() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "before");
    let me = Prepared::new(ME);
    let page = host.open("profiles", VIEW, me.request("{}"));
    let item = host.item(page);
    assert!(item.followed);
    assert_eq!(
        me.read(&item.answer)["data"]["me"],
        json!({"displayName": "Alice", "bio": "before", "picture": "", "pictureBlock": 0, "provider": ""})
    );
    assert_eq!(host.reads.len(), 1);
    // The same account, in its terminal: new words, in block 45.
    host.block(
        45,
        vec![changed("alice", Some(("Alice B.", "after")), None, None)],
    );
    let item = host.item(page);
    assert_eq!((item.block, item.pending, item.followed), (45, false, true));
    assert_eq!(
        me.read(&item.answer)["data"]["me"],
        json!({"displayName": "Alice B.", "bio": "after", "picture": "", "pictureBlock": 0, "provider": ""})
    );
    // A picture in block 46, a provider in 47, the picture gone in 48: each part by itself.
    host.block(46, vec![changed("alice", None, Some(true), None)]);
    assert_eq!(
        me.read(&host.item(page).answer)["data"]["me"],
        json!({"displayName": "Alice B.", "bio": "after", "picture": "/avatar/alice", "pictureBlock": 46, "provider": ""})
    );
    host.block(
        47,
        vec![changed("alice", None, None, Some("https://node.example"))],
    );
    assert_eq!(
        me.read(&host.item(page).answer)["data"]["me"]["provider"],
        "https://node.example"
    );
    host.block(48, vec![changed("alice", None, Some(false), None)]);
    assert_eq!(
        me.read(&host.item(page).answer)["data"]["me"],
        json!({"displayName": "Alice B.", "bio": "after", "picture": "", "pictureBlock": 48, "provider": "https://node.example"})
    );
    // A second picture is another picture: the block says so.
    host.block(49, vec![changed("alice", None, Some(true), None)]);
    host.block(50, vec![changed("alice", None, Some(true), None)]);
    let pictures: Vec<Value> = host
        .items(page)
        .iter()
        .map(|item| me.read(&item.answer)["data"]["me"]["pictureBlock"].clone())
        .collect();
    assert_eq!(pictures, vec![json!(49), json!(50)]);
    // None of it was read from the node, and the plugin asked for no pause.
    assert_eq!((host.reads.len(), host.pauses), (1, 0));
    // A call is answered from the same, while followed.
    let held: Option<profiles_client_plugin::api::Profile> = psio::from_pssz(
        &host
            .view("profile", psio::to_pssz(&("alice".to_string(),)))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(held.unwrap().display_name, "Alice B.");
    assert_eq!(host.reads.len(), 1);
}

#[test]
fn an_event_for_an_account_that_is_not_held_changes_nothing() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "");
    let me = Prepared::new(ME);
    let page = host.open("profiles", VIEW, me.request("{}"));
    host.item(page);
    host.block(
        45,
        vec![
            changed(
                "erin",
                Some(("Erin", "")),
                Some(true),
                Some("https://e.example"),
            ),
            // (Another service's event that looks the same is not this service's.)
            changed_by("tokens", "alice", Some(("Mallory", "")), None, None),
        ],
    );
    assert!(host.items(page).is_empty());
    assert_eq!(host.reads.len(), 1);
    // Nothing was kept of erin: asked about, she is read from the node (which has no profile of hers).
    let people = Prepared::new(PEOPLE);
    let other = host.open("profiles", VIEW, people.request(&accounts(&["erin"])));
    assert_eq!(
        people.read(&host.item(other).answer)["data"]["profiles"][0],
        json!({"account": "erin", "displayName": "", "bio": "", "picture": "", "pictureBlock": 0})
    );
    assert_eq!(host.reads.len(), 2);
    assert!(host.reads[1].contains("erin"), "{}", host.reads[1]);
}

#[test]
fn an_event_that_is_already_in_what_was_read_is_not_put_in_again() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "");
    host.node_has("bob", "Bob", "as of block 42");
    let people = Prepared::new(PEOPLE);
    let page = host.open("profiles", VIEW, people.request(&accounts(&["bob"])));
    let item = host.item(page);
    assert_eq!(item.block, 42);
    // The events of block 41 and 42 come after the read of block 42: what was read has them.
    host.block(41, vec![changed("bob", Some(("Bob", "older")), None, None)]);
    host.block(
        42,
        vec![changed(
            "bob",
            Some(("Bob", "as of block 42")),
            Some(true),
            None,
        )],
    );
    assert!(host.items(page).is_empty());
    // Block 43 is after it.
    host.block(43, vec![changed("bob", Some(("Bob", "newer")), None, None)]);
    assert_eq!(
        people.read(&host.item(page).answer)["data"]["profiles"][0]["bio"],
        "newer"
    );
}

#[test]
fn while_the_node_has_no_place_answers_say_so_and_nothing_is_read_as_time_passes() {
    let mut host = Host::start();
    host.hold_subscriptions = true;
    host.node_has("alice", "Alice", "");
    host.node_has("bob", "Bob", "");
    let people = Prepared::new(PEOPLE);
    let page = host.open("profiles", VIEW, people.request(&accounts(&["bob"])));
    host.items(page);
    assert_eq!((host.reads.len(), host.subscriptions.len()), (1, 1));
    no_place(&mut host);
    // The same rows, and the answer says it is not followed.
    let item = host.item(page);
    assert!(!item.followed);
    assert_eq!(
        people.read(&item.answer)["data"]["profiles"][0]["displayName"],
        "Bob"
    );
    // Subscribed again at once; the host holds it. The node stays full for an hour: each try is
    // answered and ended. Bob changes meanwhile. Nothing is read, nothing is said, no pause is asked.
    assert_eq!(host.subscriptions.len(), 2);
    host.node_has("bob", "Robert", "");
    for tries in 0..60 {
        broker::advance(60_000);
        no_place(&mut host);
        assert_eq!(host.subscriptions.len(), 3 + tries);
    }
    assert!(host.items(page).is_empty());
    assert_eq!((host.reads.len(), host.pauses), (1, 0));

    // NAVIGATION: a query opened now reads what it selects from the node, and says it is not followed.
    let opened = host.open("profiles", VIEW, people.request(&accounts(&["bob"])));
    let item = host.item(opened);
    assert!(!item.followed);
    assert_eq!(
        people.read(&item.answer)["data"]["profiles"][0]["displayName"],
        "Robert"
    );
    assert_eq!(host.reads.len(), 2);
    // (What it read is the first page's too.)
    assert_eq!(
        people.read(&host.item(page).answer)["data"]["profiles"][0]["displayName"],
        "Robert"
    );

    // AN ACTION: after the user's own change is applied, what the open queries select is read, once.
    host.node_has("bob", "Rob", "");
    let saving = save(&mut host, "Alice B.", "");
    assert!(host.reply(saving).is_some());
    assert_eq!(host.reads.len(), 3, "{:?}", host.reads);
    for query in [page, opened] {
        let item = host.items(query).pop().expect("answered again");
        assert!(!item.followed);
        assert_eq!(
            people.read(&item.answer)["data"]["profiles"][0]["displayName"],
            "Rob"
        );
    }
    broker::advance(3_600_000);
    host.serve();
    assert_eq!((host.reads.len(), host.pauses), (3, 0));
}

#[test]
fn when_following_begins_what_is_held_from_before_is_read_once_and_the_answers_say_followed() {
    let mut host = Host::start();
    host.hold_subscriptions = true;
    host.node_has("alice", "Alice", "");
    host.node_has("bob", "Bob", "");
    let people = Prepared::new(PEOPLE);
    let page = host.open(
        "profiles",
        VIEW,
        people.request(&accounts(&["bob", "carol"])),
    );
    host.items(page);
    no_place(&mut host);
    assert!(!host.item(page).followed);
    assert_eq!(host.reads.len(), 1);
    // Bob changes in block 43, unseen. Then the node has a place: its answer is of block 43,
    // and with block 44 the events come.
    host.node_has("bob", "Robert", "");
    host.answer_subscription();
    assert!(host.items(page).is_empty(), "an answer alone says nothing");
    assert_eq!(host.reads.len(), 1);
    host.block(44, vec![]);
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
    assert!(
        host.reads[1].contains("bob") && host.reads[1].contains("carol"),
        "{}",
        host.reads[1]
    );
    let item = host.item(page);
    assert!(item.followed);
    assert_eq!(
        people.read(&item.answer)["data"]["profiles"][0]["displayName"],
        "Robert"
    );
    // From here the events say it, and nothing more is read.
    host.block(45, vec![changed("carol", Some(("Carol", "")), None, None)]);
    assert_eq!(
        people.read(&host.item(page).answer)["data"]["profiles"][1]["displayName"],
        "Carol"
    );
    host.block(46, vec![]);
    assert_eq!((host.reads.len(), host.pauses), (2, 0));

    // THE CONNECTION IS LOST: said at once, nothing read; subscribed again at once.
    let before = host.subscriptions.len();
    host.end_subscription(kind::LOST);
    assert!(!host.item(page).followed);
    assert_eq!(
        (host.reads.len(), host.subscriptions.len()),
        (2, before + 1)
    );
    // Carol changes while nothing is followed. Back: read once, and followed again.
    host.node.block = 46;
    host.node_has("carol", "Caroline", "");
    host.node_has("bob", "Robert", "");
    host.answer_subscription();
    host.block(host.node.block + 1, vec![]);
    assert_eq!(host.reads.len(), 3);
    let item = host.item(page);
    assert!(item.followed);
    assert_eq!(
        people.read(&item.answer)["data"]["profiles"][1]["displayName"],
        "Caroline"
    );
}

#[test]
fn what_was_read_at_the_block_of_the_subscriptions_answer_is_not_read_again() {
    let mut host = Host::start();
    host.hold_subscriptions = true;
    host.node_has("alice", "Alice", "");
    let me = Prepared::new(ME);
    let page = host.open("profiles", VIEW, me.request("{}"));
    // Asked for and not yet heard of: what was read just now is shown as followed.
    assert!(host.item(page).followed);
    assert_eq!(host.reads.len(), 1);
    // The answer is of the block the row was read at: the events after it are all that is missing.
    host.answer_subscription();
    host.block(host.node.block + 1, vec![]);
    assert_eq!(host.reads.len(), 1);
    assert!(
        host.items(page).is_empty(),
        "the same answer: not said again"
    );
}

#[test]
fn the_users_own_change_and_the_services_event_of_it_are_one_change() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "before");
    let me = Prepared::new(ME);
    let page = host.open("profiles", VIEW, me.request("{}"));
    host.item(page);
    let words = |item: &psibase_client_plugin::live::Live| {
        me.read(&item.answer)["data"]["me"]["displayName"].clone()
    };
    // The event of it comes before the transaction's result.
    host.hold_transactions = true;
    let saving = save(&mut host, "Alice B.", "after");
    assert!(host.item(page).pending);
    host.block(
        42,
        vec![changed("alice", Some(("Alice B.", "after")), None, None)],
    );
    host.applied();
    assert!(host.reply(saving).is_some());
    let items = host.items(page);
    assert!(items.iter().all(|item| words(item) == "Alice B."));
    let last = items.last().expect("confirmed");
    assert_eq!((last.block, last.pending, last.followed), (42, false, true));
    // The result comes before the event of it: the event says nothing new.
    host.hold_transactions = false;
    let saving = save(&mut host, "Alice C.", "after");
    assert!(host.reply(saving).is_some());
    let items = host.items(page);
    assert_eq!(items.len(), 2, "not yet confirmed, then confirmed");
    host.block(
        43,
        vec![changed("alice", Some(("Alice C.", "after")), None, None)],
    );
    assert!(host.items(page).is_empty());
    // While followed, nothing is read because of the user's own change.
    assert_eq!(host.reads.len(), 1);
    // Another change of the same account, later in the block of the user's own (made elsewhere): it stands.
    host.hold_transactions = true;
    save(&mut host, "Alice D.", "after");
    host.block(
        44,
        vec![
            changed("alice", Some(("Alice D.", "after")), None, None),
            changed("alice", Some(("Alice E.", "elsewhere")), None, None),
        ],
    );
    host.applied();
    let last = host.items(page).pop().expect("confirmed");
    assert_eq!((words(&last), last.pending), (json!("Alice E."), false));
}

/// The terminal and the browser are two instances of the plugin: each
/// folds the same event into what it holds, and they say the same.
#[test]
fn two_instances_sent_the_same_event_say_the_same() {
    fn instance(event: Vec<u8>) -> (Value, usize) {
        let mut host = Host::start();
        host.node_has("alice", "Alice", "before");
        let me = Prepared::new(ME);
        let page = host.open("profiles", VIEW, me.request("{}"));
        host.item(page);
        host.block(45, vec![event]);
        let item = host.item(page);
        assert!(item.followed);
        (me.read(&item.answer), host.reads.len())
    }
    let event = changed(
        "alice",
        Some(("Alice B.", "from the terminal")),
        Some(true),
        Some("https://node.example"),
    );
    let (browser, terminal) = (
        instance(event.clone()),
        std::thread::spawn(move || instance(event)).join().unwrap(),
    );
    assert_eq!(browser, terminal);
    assert_eq!(
        browser,
        (
            json!({"data": {"me": {"displayName": "Alice B.", "bio": "from the terminal", "picture": "/avatar/alice", "pictureBlock": 45, "provider": "https://node.example"}}}),
            1
        )
    );
}
