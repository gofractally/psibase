//! What Contacts' own views watch (`live`): the list a window at a time,
//! one contact, the apps that may look up names, and the requests of other
//! apps that wait. A prepared query is answered from what the plugin HOLDS
//! of its rows, and answered again when a row is written: by the plugin, as
//! the host confirms the write, with nothing read again and no event sent
//! for a view to read by. What accounts say of themselves comes from ONE
//! live query of Profiles' plugin, and each of its answers is the next
//! answer here, with Profiles' own word on whether it is kept current.
//! Against a played host that counts what it is asked (tests/common).
//!
//! The requests' bytes and some answers are kept beside the page's tests
//! (`ui/src/fixtures/`, written again with `PSIO_WRITE_FIXTURES=1`), which
//! make the same requests and read these very answers.

mod common;

use common::*;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::testing as broker;
use serde_json::{json, Value};

const PAGE_LIST: &str = include_str!("../../ui/src/queries/list.graphql");
const PAGE_CONTACT: &str = include_str!("../../ui/src/queries/contact.graphql");
const PAGE_PERMISSIONS: &str = include_str!("../../ui/src/queries/permissions.graphql");
const PAGE_REQUEST: &str = include_str!("../../ui/src/queries/request.graphql");

const WINDOW: &str = r#"{"skip":0,"first":20,"prefix":null}"#;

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

/// A query the view keeps open, and how its answers are read.
struct Watched {
    prepared: Prepared,
    request: u64,
}

impl Watched {
    fn open(host: &mut Host, text: &str, values: &str) -> Watched {
        let prepared = Prepared::new(text);
        let request = host.open(prepared.request(values));
        Watched { prepared, request }
    }

    /// The answers that came since last asked, each as (the item, what it says).
    fn said(&self, host: &mut Host) -> Vec<(Live, Value)> {
        host.items(self.request)
            .into_iter()
            .map(|item| {
                let read = self.prepared.read(&item.answer);
                (item, read)
            })
            .collect()
    }

    /// The ONE answer that came since last asked.
    fn one(&self, host: &mut Host) -> Value {
        let mut said = self.said(host);
        assert_eq!(said.len(), 1, "one answer: {said:?}");
        said.remove(0).1
    }

    fn none(&self, host: &mut Host) {
        let said = self.said(host);
        assert!(said.is_empty(), "no answer: {said:?}");
    }
}

fn accounts(answer: &Value) -> Vec<String> {
    answer["data"]["contacts"]["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
        .iter()
        .map(|row| {
            format!(
                "{}/{}",
                row["nickname"].as_str().unwrap(),
                row["account"].as_str().unwrap()
            )
        })
        .collect()
}

/// The plugin with the list read, names by account only (nothing of
/// Profiles is in an answer, so each change is exactly one answer).
fn plain() -> Host {
    let mut host = Host::start();
    host.show_profiles(false).unwrap();
    host.status();
    host.ranges.clear();
    host.gets.clear();
    host.events.clear();
    host
}

#[test]
fn what_the_person_and_other_apps_do_reaches_the_open_queries_by_itself_and_nothing_is_read_again()
{
    let mut host = plain();
    let list = Watched::open(&mut host, PAGE_LIST, WINDOW);
    let bob = Watched::open(&mut host, PAGE_CONTACT, r#"{"account":"bob"}"#);
    let permissions = Watched::open(&mut host, PAGE_PERMISSIONS, "{}");
    let requests = Watched::open(&mut host, REQUESTS, "{}");
    let first = list.one(&mut host);
    assert_eq!(
        first["data"],
        json!({
            "status": {"contacts": 0, "profilesOn": false, "profilesRefused": false, "waiting": 0},
            "contacts": {"rows": [], "total": 0}
        })
    );
    assert_eq!(bob.one(&mut host)["data"]["contact"], Value::Null);
    assert_eq!(permissions.one(&mut host)["data"]["permissions"], json!([]));
    assert_eq!(requests.one(&mut host)["data"]["requests"], json!([]));

    // ADDED: the list and the one contact say so, each once; the queries
    // that select nothing of it say nothing.
    assert!(host.add("bob", "Buddy", "from work").done());
    let said = list.one(&mut host);
    assert_eq!(accounts(&said), ["Buddy/bob"]);
    assert_eq!(said["data"]["status"]["contacts"], 1);
    assert_eq!(said["data"]["contacts"]["total"], 1);
    assert_eq!(bob.one(&mut host)["data"]["contact"]["note"], "from work");
    permissions.none(&mut host);
    requests.none(&mut host);

    // In its place among the others, without the list being read.
    assert!(host.add("carol", "", "").done());
    assert!(host.add("dave", "Abe", "").done());
    assert_eq!(
        accounts(&list.said(&mut host).pop().unwrap().1),
        ["Abe/dave", "Buddy/bob", "/carol"]
    );
    bob.none(&mut host);

    // CHANGED: it moves to where its name is now.
    assert!(host.edit("bob", "Zed", "").done());
    assert_eq!(
        accounts(&list.one(&mut host)),
        ["Abe/dave", "/carol", "Zed/bob"]
    );
    assert_eq!(bob.one(&mut host)["data"]["contact"]["nickname"], "Zed");

    // REMOVED.
    assert!(host.remove("bob").done());
    let said = list.one(&mut host);
    assert_eq!(accounts(&said), ["Abe/dave", "/carol"]);
    assert_eq!(said["data"]["status"]["contacts"], 2);
    assert_eq!(bob.one(&mut host)["data"]["contact"], Value::Null);

    // ANOTHER APP ASKS: the request is there by itself, and counted.
    host.app("shop", "resolve", one("abe")).unwrap_err();
    let asked = requests.one(&mut host)["data"]["requests"].clone();
    assert_eq!(asked.as_array().unwrap().len(), 1);
    assert_eq!(
        (&asked[0]["app"], &asked[0]["what"], &asked[0]["text"]),
        (&json!("shop"), &json!("resolve"), &json!("abe"))
    );
    assert_eq!(list.one(&mut host)["data"]["status"]["waiting"], 1);
    // (Asked again before the person decided: the same request, said once.)
    host.app("shop", "resolve", one("abe")).unwrap_err();
    requests.none(&mut host);

    // THE DECISION IS ONE ANSWER of each query: the request gone and the
    // app allowed, together.
    let id = asked[0]["id"].as_str().unwrap().to_string();
    host.view("answer_request", psio::to_pssz(&(id, true)));
    assert_eq!(requests.one(&mut host)["data"]["requests"], json!([]));
    let allowed = permissions.one(&mut host)["data"]["permissions"].clone();
    assert_eq!(
        (allowed.as_array().unwrap().len(), &allowed[0]["app"]),
        (1, &json!("shop"))
    );
    assert_eq!(list.one(&mut host)["data"]["status"]["waiting"], 0);

    // TAKEN BACK.
    host.view("revoke", one("shop"));
    assert_eq!(permissions.one(&mut host)["data"]["permissions"], json!([]));
    list.none(&mut host);

    // NOTHING WAS READ AGAIN for any of it, and no view was told to read:
    // the one event left is the dock's, about the list's own rows.
    assert_eq!(
        (host.ranges.clone(), host.gets.clone()),
        (Vec::<String>::new(), Vec::<String>::new()),
        "the plugin read its tables again"
    );
    assert_eq!(
        host.events,
        strings(&["contacts_changed"; 5]),
        "an event for a view to read by"
    );
}

#[test]
fn a_change_is_in_an_answer_only_when_the_host_has_written_it() {
    let mut host = plain();
    assert!(host.add("carol", "", "").done());
    let list = Watched::open(&mut host, PAGE_LIST, WINDOW);
    let requests = Watched::open(&mut host, REQUESTS, "{}");
    let permissions = Watched::open(&mut host, PAGE_PERMISSIONS, "{}");
    list.one(&mut host);
    requests.one(&mut host);
    permissions.one(&mut host);

    // The host has not answered the write: the list is as it was.
    host.hold_writes = true;
    let adding = host.send("contacts", VIEW, "add", three("bob", "Buddy", ""));
    assert_eq!(host.held_writes.len(), 1);
    list.none(&mut host);
    assert!(host.reply(adding).is_none());
    host.release_writes();
    assert_eq!(accounts(&list.one(&mut host)), ["Buddy/bob", "/carol"]);
    assert!(host.reply(adding).unwrap().is_ok());

    host.hold_writes = true;
    let removing = host.send("contacts", VIEW, "remove", one("carol"));
    list.none(&mut host);
    host.release_writes();
    assert_eq!(accounts(&list.one(&mut host)), ["Buddy/bob"]);
    assert!(host.reply(removing).unwrap().is_ok());

    // A request of another app, and the person's decision about it.
    host.hold_writes = true;
    let asking = host.send("shop", "shop", "resolve", one("buddy"));
    requests.none(&mut host);
    host.release_writes();
    assert!(host.reply(asking).unwrap().is_err());
    let id = requests.one(&mut host)["data"]["requests"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    list.one(&mut host);
    host.hold_writes = true;
    let deciding = host.send(
        "contacts",
        VIEW,
        "answer_request",
        psio::to_pssz(&(id, true)),
    );
    requests.none(&mut host);
    permissions.none(&mut host);
    list.none(&mut host);
    host.release_writes();
    assert_eq!(requests.one(&mut host)["data"]["requests"], json!([]));
    assert_eq!(
        permissions.one(&mut host)["data"]["permissions"][0]["app"],
        "shop"
    );
    assert_eq!(list.one(&mut host)["data"]["status"]["waiting"], 0);
    assert!(host.reply(deciding).unwrap().is_ok());

    // "Show them": the choice is in the answer when it is kept.
    host.hold_writes = true;
    let showing = host.send("contacts", VIEW, "show_profiles", psio::to_pssz(&(true,)));
    list.none(&mut host);
    host.release_writes();
    assert_eq!(
        list.said(&mut host).pop().unwrap().1["data"]["status"]["profilesOn"],
        true
    );
    let _ = host.reply(showing);
}

#[test]
fn what_profiles_says_is_the_next_answer_with_its_word_on_whether_it_is_kept_current() {
    let mut host = Host::start();
    host.profiles = Profiles::Allows;
    host.profile("bob", "Robert Paulson", "About bob.", true);
    assert!(host.add("bob", "Buddy", "").done());
    assert!(host.add("carol", "", "").done());
    let list = Watched::open(&mut host, PAGE_LIST, WINDOW);
    let said = list.said(&mut host);
    // The first answer does not wait for Profiles: the list as it is held.
    assert_eq!(accounts(&said[0].1), ["Buddy/bob", "/carol"]);
    assert_eq!(said[0].1["data"]["contacts"]["rows"][0]["displayName"], "");
    // Then what Profiles said, as of its block, kept current as it says.
    let (item, read) = said.last().unwrap();
    assert_eq!(
        read["data"]["contacts"]["rows"][0]["displayName"],
        "Robert Paulson"
    );
    assert_eq!(
        (item.block, item.pending, item.followed),
        (host.profiles_block, false, true)
    );
    assert_eq!(
        (host.profile_opens.clone(), host.permission_asks),
        (vec![2], 0)
    );

    // PROFILES SAYS MORE BY ITSELF: the next answer here, with nothing
    // asked of it and nothing read.
    host.ranges.clear();
    host.profile("bob", "Bob the Builder", "About bob.", true);
    host.profiles_say();
    let (item, read) = list.said(&mut host).pop().unwrap();
    assert_eq!(
        read["data"]["contacts"]["rows"][0]["displayName"],
        "Bob the Builder"
    );
    assert_eq!(item.block, host.profiles_block);
    assert_eq!(
        (
            host.profile_opens.len(),
            host.profile_calls.len(),
            host.ranges.len()
        ),
        (1, 0, 0)
    );

    // A query that shows nothing of Profiles is of no block and is always
    // kept current: the rows are this device's own.
    let permissions = Watched::open(&mut host, PAGE_PERMISSIONS, "{}");
    let item = host.items(permissions.request).pop().unwrap();
    assert_eq!((item.block, item.pending, item.followed), (0, false, true));

    // PROFILES IS NOT FOLLOWED (its node pushes it nothing): said as it
    // says it, in the item, the answer the same.
    host.profiles_followed = false;
    host.profiles_say();
    let (item, read) = list.one_item(&mut host);
    assert!(!item.followed);
    assert_eq!(
        read["data"]["contacts"]["rows"][0]["displayName"],
        "Bob the Builder"
    );
    host.profiles_followed = true;
    host.profiles_say();
    assert!(list.one_item(&mut host).0.followed);

    // PROFILES' QUERY ENDED by itself: what is shown is not kept current.
    // It is not asked again because it ended: only when the person comes
    // to a page (a view opens a query), and then once.
    host.profiles_end();
    let (item, read) = list.one_item(&mut host);
    assert!(!item.followed);
    assert_eq!(read["data"]["status"]["profilesRefused"], true);
    permissions.none(&mut host);
    assert_eq!(
        (host.profile_opens.len(), host.profile_queries.len()),
        (1, 0)
    );
    let again = Watched::open(&mut host, PAGE_CONTACT, r#"{"account":"bob"}"#);
    assert_eq!(
        (host.profile_opens.len(), host.profile_queries.len()),
        (2, 1)
    );
    let (item, read) = again.said(&mut host).pop().unwrap();
    assert!(item.followed);
    assert_eq!(read["data"]["contact"]["displayName"], "Bob the Builder");
    let (item, read) = list.said(&mut host).pop().unwrap();
    assert!(item.followed);
    assert_eq!(read["data"]["status"]["profilesRefused"], false);
}

impl Watched {
    fn one_item(&self, host: &mut Host) -> (Live, Value) {
        let mut said = self.said(host);
        assert_eq!(said.len(), 1, "one answer: {said:?}");
        said.remove(0)
    }
}

#[test]
fn a_window_is_a_slice_of_the_list_in_order_and_says_how_many_there_are() {
    let mut host = plain();
    for (account, nickname) in [
        ("bob", "Ann"),
        ("carol", "anna"),
        ("dave", "Bert"),
        ("erin", ""),
        ("shop", "Annex"),
    ] {
        assert!(host.add(account, nickname, "").done(), "{account}");
    }
    let second = Watched::open(
        &mut host,
        PAGE_LIST,
        r#"{"skip":2,"first":2,"prefix":null}"#,
    );
    let said = second.one(&mut host);
    assert_eq!(accounts(&said), ["Annex/shop", "Bert/dave"]);
    assert_eq!(said["data"]["contacts"]["total"], 5);
    let found = Watched::open(
        &mut host,
        PAGE_LIST,
        r#"{"skip":1,"first":5,"prefix":" AN"}"#,
    );
    let said = found.one(&mut host);
    assert_eq!(accounts(&said), ["anna/carol", "Annex/shop"]);
    assert_eq!(said["data"]["contacts"]["total"], 3);
    // A contact that comes before a window moves it; one after it does not.
    assert!(host.edit("erin", "Aaron", "").done());
    assert_eq!(
        accounts(&second.one(&mut host)),
        ["anna/carol", "Annex/shop"]
    );
    assert!(host.edit("dave", "Zoe", "").done());
    second.none(&mut host);
    // More than a window may hold is refused, in words.
    let wide = Watched::open(
        &mut host,
        PAGE_LIST,
        r#"{"skip":0,"first":201,"prefix":null}"#,
    );
    let said = wide.one(&mut host);
    assert_eq!(said["data"]["contacts"], Value::Null);
    assert_eq!(
        said["errors"][0]["message"],
        "at most 200 contacts are in one window"
    );
}

/// THE ANSWERS THE PAGE'S TESTS READ: the page's own queries over a list
/// made here at known times.
#[test]
fn the_pages_queries_are_the_bytes_and_answers_its_tests_read() {
    let mut host = Host::start();
    host.profiles = Profiles::Allows;
    host.profile("carol", "Carol Jones", "Gardener.", true);
    broker::set_now(1_796_385_600_000);
    assert!(host.add("carol", "Aunt Carol", "lives in Lyon").done());
    broker::advance(60_000);
    assert!(host.add("bob", "", "").done());

    let list = Prepared::new(PAGE_LIST);
    let request = list.request(WINDOW);
    kept("list.request", &request);
    let query = host.open(request);
    let item = host.items(query).pop().unwrap();
    let read = list.read(&item.answer);
    assert_eq!(
        read["data"]["contacts"]["rows"][0],
        json!({
            "account": "carol", "nickname": "Aunt Carol", "note": "lives in Lyon",
            "addedAt": 1_796_385_600u64, "displayName": "Carol Jones", "bio": "Gardener.",
            "picture": "/avatar/carol", "pictureBlock": host.profiles_block
        })
    );
    assert_eq!(
        read["data"]["status"],
        json!({"contacts": 2, "profilesOn": true, "profilesRefused": false, "waiting": 0})
    );
    kept("list.answer", &item.answer);
    host.withdraw(query);

    let found = list.request(r#"{"skip":0,"first":20,"prefix":"au"}"#);
    kept("list.found.request", &found);
    let more = list.request(r#"{"skip":0,"first":40,"prefix":null}"#);
    kept("list.more.request", &more);

    let contact = Prepared::new(PAGE_CONTACT);
    let request = contact.request(r#"{"account":"carol"}"#);
    kept("contact.request", &request);
    let (item, read) = host.now_item(PAGE_CONTACT, r#"{"account":"carol"}"#);
    assert_eq!(read["data"]["contact"]["displayName"], "Carol Jones");
    kept("contact.answer", &item.answer);
    let (item, read) = host.now_item(PAGE_CONTACT, r#"{"account":"erin"}"#);
    assert_eq!(read["data"]["contact"], Value::Null);
    kept("contact.none.answer", &item.answer);

    // An app asks, at a known time: its request by its id, and the app allowed.
    broker::advance(60_000);
    host.app("shop", "resolve", one("aunt carol")).unwrap_err();
    let asked = host.requests().pop().unwrap();
    assert_eq!(asked.id, "shop-resolve-1796385720000");
    let values = json!({ "id": asked.id }).to_string();
    kept(
        "request.request",
        &Prepared::new(PAGE_REQUEST).request(&values),
    );
    let (item, read) = host.now_item(PAGE_REQUEST, &values);
    assert_eq!(
        read["data"]["request"],
        json!({"id": asked.id, "app": "shop", "origin": "shop", "what": "resolve", "text": "aunt carol", "askedAt": 1_796_385_720u64})
    );
    kept("request.answer", &item.answer);
    kept(
        "permissions.request",
        &Prepared::new(PAGE_PERMISSIONS).request("{}"),
    );
    host.view("answer_request", psio::to_pssz(&(asked.id, true)));
    let (item, read) = host.now_item(PAGE_PERMISSIONS, "{}");
    assert_eq!(
        read["data"]["permissions"],
        json!([{"app": "shop", "what": "resolve", "since": 1_796_385_720u64}])
    );
    kept("permissions.answer", &item.answer);
    let (item, read) = host.now_item(PAGE_REQUEST, &values);
    assert_eq!(read["data"]["request"], Value::Null);
    kept("request.decided.answer", &item.answer);

    // Nobody signed in: the field fails, in the schema's word.
    let mut nobody = Host::start_as("", psibase_client_plugin::store::Store::default());
    let (item, read) = nobody.now_item(PAGE_LIST, WINDOW);
    assert_eq!(read["errors"][0]["message"], "not-signed-in");
    kept("list.nobody.answer", &item.answer);
    let (item, read) = nobody.now_item(PAGE_CONTACT, r#"{"account":"carol"}"#);
    assert_eq!(read["data"]["contact"], Value::Null);
    assert_eq!(read["errors"][0]["message"], "not-signed-in");
    kept("contact.nobody.answer", &item.answer);
}

#[test]
fn a_query_let_go_of_is_answered_no_more_and_another_person_has_other_rows() {
    let mut host = plain();
    let list = Watched::open(&mut host, PAGE_LIST, WINDOW);
    list.one(&mut host);
    host.withdraw(list.request);
    assert!(host.add("bob", "", "").done());
    list.none(&mut host);
    assert_eq!(broker::tasks(), 0, "a task was left for a query let go of");
    // (Another person on this device: the host keeps other rows for them.)
    let store = std::mem::take(&mut host.store);
    let mut again = std::thread::spawn(move || {
        let mut host = Host::start_with(store);
        let list = host.shown();
        (list, host.store)
    })
    .join()
    .unwrap();
    assert_eq!(again.0, strings(&["/bob"]));
    again.0.clear();
}

#[test]
fn a_live_query_is_for_contacts_own_view() {
    let mut host = plain();
    assert!(host.add("bob", "Buddy", "").done());
    let request = Prepared::new(PAGE_LIST).request(WINDOW);
    for (origin, from) in [
        ("shop", "shop"),
        ("shop", "shop/view"),
        ("contacts", "shop"),
        ("shop", VIEW),
    ] {
        let asked = host.send(origin, from, "live", psio::to_pssz(&(request.clone(),)));
        assert_eq!(
            host.reply(asked),
            Some(Err(contacts_client_plugin::api::live::NOT_YOURS.to_string())),
            "{origin} {from}"
        );
        assert!(host.items(asked).is_empty(), "{origin} {from} was answered");
    }
}
