//! The plugin's live queries (`live(query)`): a prepared query answered
//! from what the plugin holds, and answered again when what it selects
//! changes: the user's own change at once (marked as not yet confirmed),
//! then as the chain says; the user's decisions; anybody's profile as the
//! service's events say it (more of that in `follow.rs`). Who may open one, and that none ever asks the user
//! anything. No node and no broker: a host is played here.

mod common;

use common::{changed, Host, Prepared, VIEW};
use profiles_client_plugin::api::Words;
use profiles_client_plugin::Asked;
use psibase_client_plugin::rt::testing as broker;
use serde_json::{json, Value};

const ME: &str = "{ me { account displayName bio picture pictureBlock unsavedPicture { contentType image } provider } }";
const WORDS: &str = "{ me { displayName bio } }";
const DECISIONS: &str = "{ permissions { app what since } declined { app what since } requests { id app origin what account why askedAt } }";
const PEOPLE: &str = "query($accounts: [String!]!) { permission(what: \"profiles\") { state since } profiles(accounts: $accounts) { account displayName bio picture pictureBlock } }";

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

fn accounts(names: &[&str]) -> String {
    json!({ "accounts": names }).to_string()
}

#[test]
fn the_users_own_profile_is_answered_at_once_and_the_same_query_again_from_what_is_held() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "of the host");
    host.node
        .providers
        .insert("alice".into(), "https://node.example".into());
    let me = Prepared::new(ME);
    let first = host.open("profiles", VIEW, me.request("{}"));
    let item = host.item(first);
    assert_eq!((item.block, item.pending), (41, false));
    assert_eq!(
        me.read(&item.answer),
        json!({"data": {"me": {"account": "alice", "displayName": "Alice", "bio": "of the host", "picture": "", "pictureBlock": 0, "unsavedPicture": null, "provider": "https://node.example"}}})
    );
    // One read of the node for all of it.
    assert_eq!(host.reads.len(), 1, "{:?}", host.reads);
    // The same query from a second page: the same answer, and the node is not asked.
    let second = host.open("profiles", VIEW, me.request("{}"));
    assert_eq!(host.item(second).answer, item.answer);
    assert_eq!(host.reads.len(), 1);
    // Nothing changed: nothing more is said to either.
    assert!(host.items(first).is_empty() && host.items(second).is_empty());
}

#[test]
fn a_save_shows_at_once_as_not_yet_confirmed_and_then_as_the_chain_says_in_every_open_query() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "before");
    let me = Prepared::new(WORDS);
    let pages = [
        host.open("profiles", VIEW, me.request("{}")),
        host.open("profiles", VIEW, me.request("{}")),
    ];
    for page in pages {
        assert_eq!(
            me.read(&host.item(page).answer)["data"]["me"]["displayName"],
            "Alice"
        );
    }
    let reads = host.reads.len();
    host.hold_transactions = true;
    let saving = save(&mut host, "Alice B.", "after");
    // The chain has said nothing yet: both pages show what was typed, marked.
    assert!(host.reply(saving).is_none(), "the save is still out");
    for page in pages {
        let item = host.item(page);
        assert!(item.pending, "not yet confirmed");
        assert_eq!(item.block, 41, "as of what is held");
        assert_eq!(
            me.read(&item.answer),
            json!({"data": {"me": {"displayName": "Alice B.", "bio": "after"}}})
        );
    }
    // Applied, in block 42: the same words, confirmed, as of that block. The node was not read to learn it.
    host.applied();
    assert!(host.reply(saving).is_some());
    for page in pages {
        let item = host.item(page);
        assert!(!item.pending);
        assert_eq!(item.block, 42);
        assert_eq!(
            me.read(&item.answer)["data"]["me"]["displayName"],
            "Alice B."
        );
    }
    assert_eq!(host.reads.len(), reads);
    // No view was sent an event to read by: the plugin has none.
    assert_eq!(host.events, Vec::<String>::new());
}

#[test]
fn a_save_the_chain_refuses_is_taken_back_out_of_every_open_query() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "before");
    let me = Prepared::new(WORDS);
    let page = host.open("profiles", VIEW, me.request("{}"));
    host.item(page);
    host.hold_transactions = true;
    let saving = save(&mut host, "Mallory", "");
    assert!(host.item(page).pending);
    host.refused("refused: the chain did not take it");
    let reply = host.reply(saving).expect("the save's answer");
    assert_ne!(reply.method, psibase_client_plugin::envelope::OK);
    let item = host.item(page);
    assert!(!item.pending);
    assert_eq!(
        me.read(&item.answer),
        json!({"data": {"me": {"displayName": "Alice", "bio": "before"}}})
    );
}

#[test]
fn a_picture_shows_as_its_bytes_until_the_chain_has_it_and_then_as_its_address() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "");
    let me = Prepared::new(ME);
    let page = host.open("profiles", VIEW, me.request("{}"));
    assert_eq!(
        me.read(&host.item(page).answer)["data"]["me"]["picture"],
        ""
    );
    host.hold_transactions = true;
    // (A PNG's first bytes, then bytes that are no text.)
    let bytes: Vec<u8> = [&b"\x89PNG\r\n\x1a\n"[..], &[0, 255, 128, 7]].concat();
    host.send(
        "profiles",
        VIEW,
        "set_picture",
        psio::to_pssz(&(bytes.clone(), "image/png".to_string())),
    );
    let item = host.item(page);
    assert!(item.pending);
    let mine = &me.read(&item.answer)["data"]["me"];
    assert_eq!(
        mine["unsavedPicture"],
        json!({"contentType": "image/png", "image": bytes})
    );
    assert_eq!(mine["picture"], "", "nothing serves it yet");
    host.applied();
    let item = host.item(page);
    assert!(!item.pending);
    let mine = &me.read(&item.answer)["data"]["me"];
    assert_eq!(mine["unsavedPicture"], Value::Null);
    assert_eq!(mine["picture"], "/avatar/alice");
    assert_eq!(
        mine["pictureBlock"], 42,
        "the block it changed in: who shows it asks for it again"
    );

    // Taken away: gone at once (marked), and then for good.
    host.send("profiles", VIEW, "remove_picture", psio::to_pssz(&()));
    let item = host.item(page);
    assert!(item.pending);
    assert_eq!(me.read(&item.answer)["data"]["me"]["picture"], "");
    host.applied();
    let item = host.item(page);
    assert!(!item.pending);
    let mine = &me.read(&item.answer)["data"]["me"];
    assert_eq!(
        (&mine["picture"], &mine["pictureBlock"]),
        (&json!(""), &json!(43))
    );
    assert_eq!(host.submitted.len(), 2);
}

#[test]
fn who_may_open_a_live_query() {
    let mut host = Host::start();
    host.node_has("bob", "Bob", "");
    let people = Prepared::new(PEOPLE);
    let me = Prepared::new(WORDS);
    // Profiles' own view: every field.
    let own = host.open("profiles", VIEW, people.request(&accounts(&["bob"])));
    let answer = people.read(&host.item(own).answer);
    assert_eq!(answer["data"]["profiles"][0]["displayName"], "Bob");
    assert_eq!(answer["data"]["permission"]["state"], "granted");
    // Not opened for: another app's view, the host, this app's own plugin, another app's plugin on a
    // request a third app's view started, Profiles' view's name on a request another app's view started.
    for (origin, from) in [
        ("shop", "shop/view"),
        ("profiles", "host"),
        ("profiles", "profiles"),
        ("forum", "shop"),
        ("shop", VIEW),
        ("shop/view", "shop/view"),
        ("host", "host"),
    ] {
        let refused = host.open(origin, from, me.request("{}"));
        assert!(host.items(refused).is_empty(), "{from} on {origin}");
        assert!(
            host.ended(refused)
                .is_some_and(|why| why.contains("a live query is opened by")),
            "{from} on {origin}"
        );
    }
    // Another app's plugin on its own page: opened. What is the user's own view's is not answered to it.
    let theirs = host.open("shop", "shop", me.request("{}"));
    let answer = me.read(&host.item(theirs).answer);
    assert_eq!(answer["data"], json!({ "me": null }), "{answer}");
    assert_eq!(
        answer["errors"][0]["message"],
        "this is for the Profiles app's own view"
    );
    let decisions = Prepared::new(DECISIONS);
    let theirs = host.open("shop", "shop", decisions.request("{}"));
    let answer = decisions.read(&host.item(theirs).answer);
    assert_eq!(
        answer["data"],
        json!({"permissions": null, "declined": null, "requests": null}),
        "{answer}"
    );
    assert_eq!(answer["errors"].as_array().unwrap().len(), 3);
}

#[test]
fn a_live_query_of_an_app_that_may_not_read_says_so_and_asks_the_user_nothing() {
    let mut host = Host::start();
    host.node_has("bob", "Bob", "");
    let people = Prepared::new(PEOPLE);
    let page = host.open("shop", "shop", people.request(&accounts(&["bob"])));
    let answer = people.read(&host.item(page).answer);
    assert_eq!(
        answer["data"]["permission"],
        json!({"state": "none", "since": 0}),
        "{answer}"
    );
    assert_eq!(answer["data"]["profiles"], Value::Null);
    assert_eq!(answer["errors"][0]["message"], "needs-permission");
    // Nothing was asked of the user, nothing written down, and nothing read of the node for it.
    assert_eq!(host.other, Vec::<String>::new());
    assert_eq!((host.store.len("Asked"), host.store.len("Raised")), (0, 0));
    assert!(host.reads.is_empty(), "{:?}", host.reads);
    // Opened again and again: still nothing.
    for _ in 0..3 {
        let again = host.open("shop", "shop", people.request(&accounts(&["bob"])));
        host.item(again);
    }
    assert_eq!(host.other, Vec::<String>::new());
    assert_eq!(host.store.len("Asked"), 0);
}

fn id_of(refusal: &str) -> String {
    refusal
        .split(' ')
        .nth(2)
        .unwrap()
        .trim_end_matches(':')
        .to_string()
}

#[test]
fn an_app_asks_in_so_many_words_and_its_open_query_is_answered_when_the_user_decides() {
    let mut host = Host::start();
    host.node_has("bob", "Bob", "");
    let people = Prepared::new(PEOPLE);
    let decisions = Prepared::new(DECISIONS);
    let shop = host.open("shop", "shop", people.request(&accounts(&["bob"])));
    let own = host.open("profiles", VIEW, decisions.request("{}"));
    host.item(shop);
    assert_eq!(
        decisions.read(&host.item(own).answer)["data"]["requests"],
        json!([])
    );

    // Only an app's plugin on its own page asks: not a view, not on a request another app's view started.
    let ask = psio::to_pssz(&(
        "profiles".to_string(),
        "  to show who you trade with  ".to_string(),
    ));
    for (origin, from) in [
        ("shop", "shop/view"),
        ("profiles", VIEW),
        ("forum", "shop"),
        ("profiles", "host"),
        ("shop/view", "shop/view"),
        ("host", "host"),
    ] {
        assert!(
            host.call_on(origin, from, "request_permission", ask.clone())
                .is_err(),
            "{from} on {origin}"
        );
    }
    assert_eq!((host.store.len("Asked"), host.other.len()), (0, 0));
    // And for nothing but what Profiles gives.
    assert!(host
        .call_on(
            "shop",
            "shop",
            "request_permission",
            psio::to_pssz(&("keys".to_string(), String::new()))
        )
        .is_err());
    assert_eq!(host.store.len("Asked"), 0);

    broker::set_now(1_700_000_000_000);
    let asked = host
        .call_on("shop", "shop", "request_permission", ask.clone())
        .unwrap_err();
    assert!(asked.starts_with("needs-user: profiles "), "{asked}");
    assert_eq!(
        host.other,
        vec!["present".to_string()],
        "the question is raised, once"
    );
    // The app's open query says a request waits; the user's own view lists it, with the app's reason.
    let answer = people.read(&host.item(shop).answer);
    assert_eq!(
        answer["data"]["permission"],
        json!({"state": "asked", "since": 1700000000})
    );
    assert_eq!(answer["data"]["profiles"], Value::Null);
    let waiting = decisions.read(&host.item(own).answer);
    assert_eq!(
        waiting["data"]["requests"],
        json!([{"id": id_of(&asked), "app": "shop", "origin": "shop", "what": "profiles", "account": "", "why": "to show who you trade with", "askedAt": 1700000000}])
    );
    // Asked again while it waits: the same request, and the question is not raised again.
    broker::advance(60_000);
    let again = host
        .call_on("shop", "shop", "request_permission", ask.clone())
        .unwrap_err();
    assert_eq!(id_of(&again), id_of(&asked));
    assert_eq!(host.other.len(), 1);
    assert_eq!(host.store.len("Asked"), 1);

    // The user allows it, a day later: the permission is a row with that date, the app's open query
    // has the profiles, and its ask, delivered once more, is done.
    broker::set_now(1_700_086_400_000);
    host.view("answer_request", psio::to_pssz(&(id_of(&asked), true)))
        .unwrap();
    let answer = people.read(&host.item(shop).answer);
    assert_eq!(
        answer["data"]["permission"],
        json!({"state": "granted", "since": 1700086400})
    );
    assert_eq!(
        answer["data"]["profiles"][0],
        json!({"account": "bob", "displayName": "Bob", "bio": "", "picture": "", "pictureBlock": 0})
    );
    assert_eq!(answer.get("errors"), None);
    let listed = decisions.read(&host.item(own).answer);
    assert_eq!(
        listed["data"]["permissions"],
        json!([{"app": "shop", "what": "profiles", "since": 1700086400}])
    );
    assert_eq!(listed["data"]["requests"], json!([]));
    host.call_on("shop", "shop", "request_permission", ask)
        .unwrap();

    // Taken back: the app's open query says so at once.
    host.view("revoke", psio::to_pssz(&("shop".to_string(),)))
        .unwrap();
    let answer = people.read(&host.item(shop).answer);
    assert_eq!(answer["data"]["permission"]["state"], "none");
    assert_eq!(answer["data"]["profiles"], Value::Null);
}

#[test]
fn a_no_is_dated_and_kept_and_the_apps_query_says_declined() {
    let mut host = Host::start();
    let people = Prepared::new(PEOPLE);
    let shop = host.open("shop", "shop", people.request(&accounts(&["bob"])));
    host.item(shop);
    let ask = psio::to_pssz(&("profiles".to_string(), String::new()));
    let asked = host
        .call_on("shop", "shop", "request_permission", ask.clone())
        .unwrap_err();
    host.item(shop);
    broker::set_now(1_700_000_000_000);
    host.view("answer_request", psio::to_pssz(&(id_of(&asked), false)))
        .unwrap();
    let answer = people.read(&host.item(shop).answer);
    assert_eq!(
        answer["data"]["permission"],
        json!({"state": "declined", "since": 1700000000})
    );
    assert_eq!(answer["errors"][0]["message"], "declined");
    // Asking again: refused at once, and the question is not raised again.
    host.other.clear();
    let refused = host
        .call_on("shop", "shop", "request_permission", ask)
        .unwrap_err();
    assert!(refused.starts_with("declined: "), "{refused}");
    assert_eq!(host.other, Vec::<String>::new());
}

#[test]
fn the_profiles_of_a_page_are_one_stream_read_in_one_query_and_sent_again_when_one_of_them_changes()
{
    let mut host = Host::start();
    host.node_has("bob", "Bob", "b");
    host.node_has("carol", "Carol", "");
    host.node.pictures.insert("carol".into());
    let people = Prepared::new(PEOPLE);
    let page = host.open(
        "profiles",
        VIEW,
        people.request(&accounts(&["carol", "Not A Name", "bob", "dave"])),
    );
    let item = host.item(page);
    // One entry for each name asked, in the order asked. "Not A Name" is no account's name and dave has
    // made no profile: each is null at its place.
    assert_eq!(
        people.read(&item.answer)["data"]["profiles"],
        json!([
            {"account": "carol", "displayName": "Carol", "bio": "", "picture": "/avatar/carol", "pictureBlock": 0},
            null,
            {"account": "bob", "displayName": "Bob", "bio": "b", "picture": "", "pictureBlock": 0},
            null,
        ])
    );
    assert_eq!(
        host.reads.len(),
        1,
        "one query to the node for the whole page: {:?}",
        host.reads
    );
    for name in ["bob", "carol", "dave"] {
        assert!(
            host.reads[0].contains(&format!("profile(account: \"{name}\")")),
            "{}",
            host.reads[0]
        );
    }
    assert_eq!(
        host.subscriptions.len(),
        1,
        "the service's events are followed"
    );
    let second = host.open("profiles", VIEW, people.request(&accounts(&["bob"])));
    host.item(second);
    assert_eq!(
        (host.reads.len(), host.subscriptions.len()),
        (1, 1),
        "one subscription, however many queries are open"
    );

    // An hour on: nothing is read and nothing is said, and the plugin asked for no pause.
    broker::advance(3_600_000);
    host.block(43, vec![]);
    assert!(host.items(page).is_empty() && host.items(second).is_empty());
    assert_eq!((host.reads.len(), host.pauses), (1, 0));
    // Block 44: bob changed his name, dave made a profile, carol took her picture away. The events say
    // it: each open query that selects one of them is answered again, whole, and the node is not read.
    host.block(
        44,
        vec![
            changed("bob", Some(("Robert", "b")), None, None),
            changed("dave", Some(("Dave", "")), None, None),
            changed("carol", None, Some(false), None),
        ],
    );
    assert_eq!(host.reads.len(), 1);
    let item = host.item(page);
    assert_eq!((item.block, item.followed), (44, true));
    let rows = &people.read(&item.answer)["data"]["profiles"];
    assert_eq!(
        rows[0],
        json!({"account": "carol", "displayName": "Carol", "bio": "", "picture": "", "pictureBlock": 44})
    );
    assert_eq!(rows[1], Value::Null);
    assert_eq!(rows[2]["displayName"], "Robert");
    assert_eq!(
        rows[3],
        json!({"account": "dave", "displayName": "Dave", "bio": "", "picture": "", "pictureBlock": 0})
    );
    assert_eq!(rows.as_array().unwrap().len(), 4);
    assert_eq!(
        people.read(&host.item(second).answer)["data"]["profiles"][0]["displayName"],
        "Robert"
    );
}

#[test]
fn more_accounts_than_the_most_fail_that_field_and_exactly_the_most_are_answered() {
    let mut host = Host::start();
    let people = Prepared::new(PEOPLE);
    let names: Vec<String> = (0..=profiles_client_plugin::api::live::MAX_PROFILES)
        .map(|i| format!("acct{i}"))
        .collect();
    let most = host.open(
        "profiles",
        VIEW,
        people.request(&json!({"accounts": &names[1..]}).to_string()),
    );
    let answer = people.read(&host.item(most).answer);
    assert_eq!(answer["data"]["profiles"].as_array().unwrap().len(), 200);
    assert_eq!(host.reads.len(), 4, "fifty accounts to a query");
    let over = host.open(
        "profiles",
        VIEW,
        people.request(&json!({"accounts": names}).to_string()),
    );
    let answer = people.read(&host.item(over).answer);
    assert_eq!(answer["data"]["profiles"], Value::Null);
    assert!(
        answer["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("at most 200"),
        "{answer}"
    );
    assert_eq!(host.reads.len(), 4);
}

#[test]
fn a_query_withdrawn_while_the_node_is_read_for_it_does_not_keep_the_next_one_waiting() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "");
    let me = Prepared::new(WORDS);
    // The node is slow to answer, and the page goes meanwhile.
    host.hold_reads = true;
    let gone = host.open("profiles", VIEW, me.request("{}"));
    assert!(host.items(gone).is_empty());
    host.withdraw(gone);
    host.answer_reads();
    host.hold_reads = false;
    // The page opened again is answered.
    let again = host.open("profiles", VIEW, me.request("{}"));
    let item = host.item(again);
    assert_eq!(
        me.read(&item.answer)["data"]["me"]["displayName"],
        "Alice",
        "{:?}",
        me.read(&item.answer)
    );
    assert!(host.items(gone).is_empty());
}

#[test]
fn a_query_that_was_withdrawn_is_answered_no_more_and_nothing_is_read_for_it() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "");
    let me = Prepared::new(WORDS);
    let kept = host.open("profiles", VIEW, me.request("{}"));
    let gone = host.open("profiles", VIEW, me.request("{}"));
    host.item(kept);
    host.item(gone);
    host.withdraw(gone);
    let saving = save(&mut host, "Alice B.", "");
    assert!(host.reply(saving).is_some());
    assert_eq!(
        host.items(kept).len(),
        2,
        "not yet confirmed, then confirmed"
    );
    assert!(host.items(gone).is_empty());
    // The last one withdrawn: the subscription is let go of at the node's next word, and nothing is read.
    host.withdraw(kept);
    let reads = host.reads.len();
    broker::advance(60_000);
    host.block(
        50,
        vec![changed("alice", Some(("Alice C.", "")), None, None)],
    );
    assert_eq!((host.reads.len(), host.pauses), (reads, 0));
    // A query opened after that is followed by a subscription of its own.
    assert_eq!(host.subscriptions.len(), 1);
    let again = host.open("profiles", VIEW, me.request("{}"));
    host.item(again);
    assert_eq!(host.subscriptions.len(), 2);
}

#[test]
fn a_request_written_down_before_requests_had_a_reason_is_still_read() {
    #[derive(psio::PsszPack, psio::PsszUnpack)]
    struct Before {
        id: String,
        app: String,
        origin: String,
        what: String,
        account: String,
        asked_at: u64,
    }
    let old = psio::to_pssz(&Before {
        id: "ab".into(),
        app: "forum".into(),
        origin: "forum".into(),
        what: "profiles".into(),
        account: "bob".into(),
        asked_at: 7,
    });
    let row: Asked = psio::from_pssz(&old).unwrap();
    assert_eq!(
        (row.app.as_str(), row.asked_at, row.why),
        ("forum", 7, None)
    );
}

/// How often the plugin had the host read each table of the user's
/// decisions whole since last asked: (Permission, Declined, Asked).
fn ranged(host: &mut Host) -> (usize, usize, usize) {
    (
        host.ranged("Permission"),
        host.ranged("Declined"),
        host.ranged("Asked"),
    )
}

#[test]
fn the_users_decisions_reach_the_open_query_by_themselves_and_nothing_is_read_again() {
    let mut host = Host::start();
    let decisions = Prepared::new(DECISIONS);
    let own = host.open("profiles", VIEW, decisions.request("{}"));
    let item = host.item(own);
    assert_eq!(
        decisions.read(&item.answer),
        json!({"data": {"permissions": [], "declined": [], "requests": []}})
    );
    // Read once: each table, whole.
    assert_eq!(ranged(&mut host), (1, 1, 1));

    // Another app asks. The view asked nothing more, and its query says the request.
    broker::set_now(1_700_000_000_000);
    let ask = psio::to_pssz(&("profiles".to_string(), "to greet you".to_string()));
    let asked = host
        .call_on("shop", "shop", "request_permission", ask)
        .unwrap_err();
    let answer = decisions.read(&host.item(own).answer);
    assert_eq!(
        answer["data"]["requests"],
        json!([{"id": id_of(&asked), "app": "shop", "origin": "shop", "what": "profiles", "account": "", "why": "to greet you", "askedAt": 1700000000}])
    );
    // (Whether a request of that app is on record is the asking call's own read, once.)
    assert_eq!(ranged(&mut host), (0, 0, 1));

    // The user gives two apps a permission in their own view: in the order of the apps' names.
    for app in ["wallet", "bank"] {
        host.view("grant", psio::to_pssz(&(app.to_string(),)))
            .unwrap();
    }
    let answer = decisions.read(&host.items(own).pop().unwrap().answer);
    assert_eq!(
        answer["data"]["permissions"],
        json!([{"app": "bank", "what": "profiles", "since": 1700000000}, {"app": "wallet", "what": "profiles", "since": 1700000000}])
    );
    // The user says no to the app that asked: the request is gone and the no is listed, in ONE answer.
    host.view("answer_request", psio::to_pssz(&(id_of(&asked), false)))
        .unwrap();
    let answer = decisions.read(&host.item(own).answer);
    assert_eq!(answer["data"]["requests"], json!([]));
    assert_eq!(
        answer["data"]["declined"],
        json!([{"app": "shop", "what": "profiles", "since": 1700000000}])
    );
    // A permission is taken back, and the no is forgotten.
    host.view("revoke", psio::to_pssz(&("bank".to_string(),)))
        .unwrap();
    let answer = decisions.read(&host.item(own).answer);
    assert_eq!(
        answer["data"]["permissions"],
        json!([{"app": "wallet", "what": "profiles", "since": 1700000000}])
    );
    host.view("ask_again", psio::to_pssz(&("shop".to_string(),)))
        .unwrap();
    let item = host.item(own);
    assert_eq!(decisions.read(&item.answer)["data"]["declined"], json!([]));
    // A no turned into a yes in the user's own view: one answer.
    let asked = host
        .call_on(
            "shop",
            "shop",
            "request_permission",
            psio::to_pssz(&("profiles".to_string(), String::new())),
        )
        .unwrap_err();
    host.items(own);
    host.ranges.clear();
    host.view("grant", psio::to_pssz(&("shop".to_string(),)))
        .unwrap();
    let answer = decisions.read(&host.item(own).answer);
    assert_eq!(answer["data"]["requests"], json!([]), "{asked}");
    assert_eq!(
        answer["data"]["permissions"][0]["app"],
        json!("shop"),
        "{answer}"
    );
    // What is held was never read again, and no view was sent an event to read by.
    assert_eq!(ranged(&mut host), (0, 0, 0));
    assert_eq!(host.events, Vec::<String>::new());
    // A query opened now is answered from what is held: the same, and nothing is read for it.
    let second = host.open("profiles", VIEW, decisions.request("{}"));
    assert_eq!(decisions.read(&host.item(second).answer), answer);
    assert_eq!(ranged(&mut host), (0, 0, 0));
}

#[test]
fn a_decision_changes_what_is_answered_only_when_the_host_has_written_it() {
    let mut host = Host::start();
    let decisions = Prepared::new(DECISIONS);
    let people = Prepared::new(PEOPLE);
    let asked = host
        .call_on(
            "shop",
            "shop",
            "request_permission",
            psio::to_pssz(&("profiles".to_string(), String::new())),
        )
        .unwrap_err();
    let own = host.open("profiles", VIEW, decisions.request("{}"));
    let shop = host.open("shop", "shop", people.request(&accounts(&[])));
    assert_eq!(
        decisions.read(&host.item(own).answer)["data"]["requests"][0]["id"],
        json!(id_of(&asked))
    );
    assert_eq!(
        people.read(&host.item(shop).answer)["data"]["permission"]["state"],
        "asked"
    );

    // The user allows it. The host has not written the rows yet: nothing is said to anybody.
    host.hold_writes = true;
    let deciding = host.send(
        "profiles",
        VIEW,
        "answer_request",
        psio::to_pssz(&(id_of(&asked), true)),
    );
    assert!(host.reply(deciding).is_none(), "the decision is still out");
    assert!(!host.held_writes.is_empty());
    assert!(host.items(own).is_empty() && host.items(shop).is_empty());
    // Written: both queries say so, by themselves, once.
    host.release_writes();
    assert!(host.reply(deciding).is_some());
    let answer = decisions.read(&host.item(own).answer);
    assert_eq!(answer["data"]["requests"], json!([]));
    assert_eq!(answer["data"]["permissions"][0]["app"], "shop");
    assert_eq!(
        people.read(&host.item(shop).answer)["data"]["permission"]["state"],
        "granted"
    );

    // Taken back: the same, written first.
    host.hold_writes = true;
    let taking = host.send(
        "profiles",
        VIEW,
        "revoke",
        psio::to_pssz(&("shop".to_string(),)),
    );
    assert!(host.reply(taking).is_none());
    assert!(host.items(own).is_empty() && host.items(shop).is_empty());
    host.release_writes();
    assert_eq!(
        decisions.read(&host.item(own).answer)["data"]["permissions"],
        json!([])
    );
    assert_eq!(
        people.read(&host.item(shop).answer)["data"]["permission"]["state"],
        "none"
    );
    assert_eq!(host.events, Vec::<String>::new());
}
