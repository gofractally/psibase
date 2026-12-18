//! The Contacts app's live queries (`live`, gofractally/psibase#2583): a
//! query the app's own view opens is answered at once and again when its
//! answer changes, with nothing asked by the view in between.
//!
//! The list is on the device: the host played here keeps the plugin's
//! persistent tables, answers the one question the plugin asks of its own
//! service (does an account exist), plays Profiles' plugin, and files the
//! answers each open query was given. It sees every question the plugin
//! asks of the node.

use contacts_client_plugin::__dispatcher as plugin;
use profiles_client_api::Profile;
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use serde_json::json;
use std::collections::BTreeMap;

const VIEW: &str = "contacts/view";
const APP: &str = "contacts";

struct Host {
    store: Store,
    /// The accounts of the network.
    accounts: Vec<&'static str>,
    /// account -> display name, as Profiles has them; none: Profiles has
    /// not let Contacts read.
    names: Option<Vec<(&'static str, &'static str)>>,
    /// The queries the plugin had the host make of its service.
    queries: Vec<String>,
    /// The device's storage does not answer, and how often it was asked.
    storage_down: bool,
    storage_asks: usize,
    /// How many calls Profiles' plugin got.
    profile_calls: usize,
    items: BTreeMap<u64, Vec<Live>>,
    ended: BTreeMap<u64, String>,
    replies: BTreeMap<u64, Result<Vec<u8>, String>>,
    next: u64,
}

impl Host {
    fn start(user: &str) -> Host {
        broker::reset();
        let mut host = Host {
            store: Store::default(),
            accounts: vec!["alice", "bob", "carol", "dave"],
            names: None,
            queries: Vec::new(),
            storage_down: false,
            storage_asks: 0,
            profile_calls: 0,
            items: BTreeMap::new(),
            ended: BTreeMap::new(),
            replies: BTreeMap::new(),
            next: 100,
        };
        broker::login(plugin, user, APP, "c0ffee");
        host.settle();
        host
    }

    /// `user` signs in at the same client.
    fn login(&mut self, user: &str) {
        broker::login(plugin, user, APP, "c0ffee");
        self.settle();
    }

    /// Runs the plugin until it waits, serving what it asks of the host.
    fn settle(&mut self) {
        broker::tick();
        for _ in 0..2000 {
            let out = broker::sent();
            if out.is_empty() {
                return;
            }
            for e in out {
                match (e.in_reply_to, e.method.as_str()) {
                    (Some(request), NEXT) => {
                        let item = psio::from_pssz::<Live>(&e.body).expect("a live query's item");
                        self.items.entry(request).or_default().push(item);
                        continue;
                    }
                    (Some(request), OK) => {
                        self.replies.insert(request, Ok(e.body));
                        continue;
                    }
                    (Some(request), ERROR) => {
                        let why = psio::from_pssz::<String>(&e.body).unwrap_or_default();
                        self.ended.insert(request, why.clone());
                        self.replies.insert(request, Err(why));
                        continue;
                    }
                    _ => {}
                }
                if e.in_reply_to.is_some() || e.request == 0 {
                    continue;
                }
                if e.to == "profiles" {
                    self.profile_calls += 1;
                    let accounts: Vec<String> = if e.method == "profiles" {
                        psio::from_pssz::<(Vec<String>,)>(&e.body).unwrap().0
                    } else {
                        vec![psio::from_pssz::<(String,)>(&e.body).unwrap().0]
                    };
                    let (method, body) = match &self.names {
                        Some(names) => {
                            let of = |account: &String| Profile {
                                account: account.clone(),
                                display_name: names
                                    .iter()
                                    .find(|(a, _)| a == account)
                                    .map(|(_, name)| name.to_string())
                                    .unwrap_or_default(),
                                ..Profile::default()
                            };
                            if e.method == "profiles" {
                                (OK, psio::to_pssz(&accounts.iter().map(of).collect::<Vec<_>>()))
                            } else {
                                (OK, psio::to_pssz(&Some(of(&accounts[0]))))
                            }
                        }
                        None => (ERROR, psio::to_pssz(&"needs-user: profiles contacts-1: whether contacts may read profiles is yours to decide, in profiles".to_string())),
                    };
                    broker::reply(plugin, e.request, method, body);
                    continue;
                }
                assert_eq!(e.to, HOST, "the plugin sent a request to {}", e.to);
                if e.method.starts_with("table_") {
                    self.storage_asks += 1;
                    if self.storage_down {
                        broker::reply(plugin, e.request, ERROR, psio::to_pssz(&"this device's storage is not answering".to_string()));
                        continue;
                    }
                }
                let body = match e.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&e.body).unwrap();
                        psio::to_pssz(&self.store.get(&a.table, &a.key))
                    }
                    "table_range" => {
                        let a: args::table_range = psio::from_pssz(&e.body).unwrap();
                        psio::to_pssz(&self.store.range(&a.table, &a.page).unwrap())
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&e.body).unwrap();
                        psio::to_pssz(&self.store.apply(&a.writes))
                    }
                    "query" => {
                        let a: args::query = psio::from_pssz(&e.body).unwrap();
                        let query = String::from_utf8(a.request.body).unwrap();
                        self.queries.push(query.clone());
                        let fields: Vec<String> = query
                            .split("exists(account: \"")
                            .skip(1)
                            .enumerate()
                            .map(|(i, part)| {
                                let name = part.split('"').next().unwrap();
                                format!("\"a{i}\":{}", self.accounts.contains(&name))
                            })
                            .collect();
                        psio::to_pssz(&format!("{{\"data\":{{{}}}}}", fields.join(",")).into_bytes())
                    }
                    "present" | "dismiss" | "dismiss_to" => Vec::new(),
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, e.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    fn deliver(&mut self, from: &str, origin: &str, method: &str, body: Vec<u8>) -> u64 {
        self.next += 1;
        let request = self.next;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: from.to_string(),
                origin: Some(origin.to_string()),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        self.settle();
        request
    }

    /// This app's own view opens a live query.
    fn open(&mut self, query: Vec<u8>) -> u64 {
        self.deliver(VIEW, APP, "live", psio::to_pssz(&(query,)))
    }

    /// A call of this app's own view (ANY of its views: another tab's is
    /// the same sender to the same plugin).
    fn call(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        let request = self.deliver(VIEW, APP, method, body);
        self.replies.remove(&request).expect("an answer")
    }

    fn add(&mut self, account: &str, nickname: &str) {
        let outcome: contacts_client_plugin::api::Outcome = psio::from_pssz(
            &self
                .call("add", psio::to_pssz(&(account.to_string(), nickname.to_string(), String::new())))
                .unwrap(),
        )
        .unwrap();
        assert!(outcome.done(), "{}", outcome.text);
    }

    /// The answers the query was given since they were last taken.
    fn items(&mut self, request: u64) -> Vec<Live> {
        self.settle();
        self.items.remove(&request).unwrap_or_default()
    }

    fn last(&mut self, request: u64) -> Option<Live> {
        self.items(request).pop()
    }

    /// The view lets go of a live query.
    fn withdraw(&mut self, request: u64) {
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                from: HOST.to_string(),
                method: CANCEL.to_string(),
                body: psio::to_pssz(&request),
                ..Envelope::default()
            },
            plugin,
        );
        self.settle();
    }
}

/// A query prepared against the schema the plugin publishes, as a view
/// has it when it is built; here, with the compiler at hand.
struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    fn new(text: &str) -> Prepared {
        let schema = psio::graphql::GqlSchema::from_bytes(include_bytes!("../api/schema.bin"))
            .expect("the published schema");
        let query = psio::graphql::Query::prepare(&schema, text, None, &psio::graphql::Variables::new(), None)
            .unwrap_or_else(|e| panic!("{text}: {e:?}"));
        Prepared { schema, query }
    }

    fn request(&self, values: &str) -> Vec<u8> {
        let values = psio::graphql::variables_from_json(values).unwrap();
        self.query.request(&self.schema, &values, None).unwrap()
    }

    fn read(&self, answer: &[u8]) -> serde_json::Value {
        serde_json::from_str(&self.query.response_json(&self.schema, None, answer).unwrap()).unwrap()
    }
}

const LIST: &str = r#"{ user status { contacts waiting } contacts(first: 20, prefix: "") { rows { account nickname } more } }"#;
const IS: &str = r#"query($a: String!) { user isContact(account: $a) }"#;

/// The faults this catches: a change of the list not said to the open
/// queries (`live::changed` left out of what tells the views: a contact
/// added in another tab, or in the dock, never shows on the open page); an
/// answer said again when nothing changed (a view drawn again for
/// nothing).
#[test]
fn a_contact_added_in_any_view_of_the_device_shows_on_every_open_query_with_nothing_asked() {
    let mut host = Host::start("alice");
    let (list, is) = (Prepared::new(LIST), Prepared::new(IS));
    let (a, b) = (host.open(list.request("{}")), host.open(is.request(r#"{"a":"bob"}"#)));
    assert_eq!(
        list.read(&host.last(a).expect("the list").answer)["data"],
        json!({ "user": "alice", "status": { "contacts": 0, "waiting": 0 }, "contacts": { "rows": [], "more": false } })
    );
    let first = host.last(b).expect("whether bob is one");
    assert!(first.followed, "every change is the plugin's own: an answer is current");
    assert_eq!(is.read(&first.answer)["data"], json!({ "user": "alice", "isContact": false }));
    let asked = host.queries.len();

    // Another tab of the same device adds bob: the same plugin does it.
    host.add("bob", "Bobby");
    assert_eq!(
        list.read(&host.last(a).expect("the list after it").answer)["data"]["contacts"]["rows"],
        json!([{ "account": "bob", "nickname": "Bobby" }])
    );
    assert_eq!(is.read(&host.last(b).expect("bob is one now").answer)["data"]["isContact"], json!(true));
    // (The command asked whether bob exists; the open queries asked the node nothing.)
    assert_eq!(host.queries.len(), asked + 1, "{:?}", host.queries);

    // A contact that has nothing to do with what `isContact` selects: the
    // list is answered again, and that query is not.
    host.add("carol", "");
    assert_eq!(
        list.read(&host.last(a).expect("the list").answer)["data"]["status"]["contacts"],
        json!(2)
    );
    assert!(host.items(b).is_empty(), "an answer that did not change is not sent");

    // Removed (in any view): both say so.
    host.call("remove", psio::to_pssz(&("bob".to_string(),))).unwrap();
    assert_eq!(is.read(&host.last(b).expect("bob is none now").answer)["data"]["isContact"], json!(false));
    assert_eq!(
        list.read(&host.last(a).expect("the list").answer)["data"]["contacts"]["rows"],
        json!([{ "account": "carol", "nickname": "" }])
    );

    // Let go: nothing more is said.
    host.withdraw(a);
    host.add("dave", "");
    assert!(host.items(a).is_empty(), "a withdrawn query is answered no more");
}

/// The fault this catches: a list by key that leaves out who is not a
/// contact, so that a view marks the wrong row.
#[test]
fn several_accounts_are_answered_in_the_order_asked_with_null_for_who_is_no_contact() {
    let mut host = Host::start("alice");
    host.add("carol", "Caz");
    host.add("bob", "");
    let asked = host.queries.len();
    let several = Prepared::new("query($a: [String!]!) { contactsOf(accounts: $a) { account nickname } }");
    let q = host.open(several.request(r#"{"a":["bob","dave","Not A Name","carol"]}"#));
    assert_eq!(
        several.read(&host.last(q).expect("the answer").answer)["data"]["contactsOf"],
        json!([{ "account": "bob", "nickname": "" }, null, null, { "account": "carol", "nickname": "Caz" }])
    );
    assert_eq!(host.queries.len(), asked, "nothing is asked of the node for it");
    assert_eq!(host.profile_calls, 0, "nothing is asked of Profiles for it");
    let many: Vec<String> = (0..201).map(|i| format!("a{i}")).collect();
    let q = host.open(several.request(&json!({ "a": many }).to_string()));
    let said = several.read(&host.last(q).expect("the refusal").answer);
    assert!(said["errors"][0]["message"].as_str().unwrap_or("").contains("at most 200"), "{said}");
}

/// The fault this catches: an answer read for one account shown once
/// another has signed in at the same client (bob shown alice's contacts),
/// or nobody shown anybody's.
#[test]
fn another_accounts_list_is_never_shown_and_nobody_is_shown_none() {
    let mut host = Host::start("alice");
    host.add("carol", "Secret friend");
    let list = Prepared::new(LIST);
    let a = host.open(list.request("{}"));
    assert_eq!(list.read(&host.last(a).unwrap().answer)["data"]["user"], json!("alice"));
    // Nobody: every field of the list fails, in a word a view can tell.
    host.login("");
    let said = list.read(&host.last(a).expect("nobody's answer").answer);
    assert_eq!(said["data"]["contacts"], json!(null), "{said}");
    assert!(said.to_string().contains("not-signed-in"), "{said}");
    assert!(!said.to_string().contains("Secret friend"), "{said}");
}

/// The fault this catches: a live query opened by another app's view or
/// plugin answered: the list is the user's, and another app gets one
/// contact the user picks and never the list.
#[test]
fn only_contacts_own_view_opens_a_live_query() {
    let mut host = Host::start("alice");
    host.add("carol", "Secret friend");
    let list = Prepared::new(LIST);
    for (from, origin) in [("evil/view", "evil"), ("evil", "evil"), ("evil", "contacts"), ("contacts/view", "evil")] {
        let q = host.deliver(from, origin, "live", psio::to_pssz(&(list.request("{}"),)));
        assert!(host.items(q).is_empty(), "{from} in {origin} was answered");
        assert!(host.ended.get(&q).is_some_and(|why| why.contains("own view")), "{from} in {origin}");
    }
}

/// The faults this catches: what Profiles says of a contact not said to
/// the open list when it comes (names appear only after something else
/// changes); the list read from Profiles again and again (each answer
/// asking Profiles anew).
#[test]
fn what_profiles_says_of_a_contact_reaches_the_open_list_and_is_asked_once() {
    let mut host = Host::start("alice");
    host.names = Some(vec![("bob", "Robert B.")]);
    host.add("bob", "");
    let list = Prepared::new(r#"{ contacts(first: 20, prefix: "") { rows { account displayName } } status { profilesRefused } }"#);
    let a = host.open(list.request("{}"));
    let said = list.read(&host.last(a).expect("the list, with the name").answer);
    assert_eq!(said["data"]["contacts"]["rows"], json!([{ "account": "bob", "displayName": "Robert B." }]), "{said}");
    assert_eq!(host.profile_calls, 1, "one call for the accounts the list shows");
    host.add("carol", "");
    host.last(a);
    assert_eq!(host.profile_calls, 2, "only who was not known is asked about");
}

/// The faults this catches: a failure of a read not said (a page left
/// with nothing to show and nothing to press); the failed read made again
/// by itself; or kept for ever (a "Try again" that tries nothing).
#[test]
fn a_failure_is_said_in_words_and_the_read_is_made_again_when_the_query_is_opened_anew() {
    let mut host = Host::start("alice");
    host.add("bob", "");
    let list = Prepared::new(LIST);
    // The device's storage does not answer while the requests are read.
    host.storage_down = true;
    let asks = Prepared::new("{ user requests { id } }");
    let a = host.open(asks.request("{}"));
    let said = asks.read(&host.last(a).expect("the failure").answer);
    assert_eq!(said["data"]["requests"], json!(null), "{said}");
    assert!(said["errors"][0]["message"].as_str().unwrap_or("").contains("storage is not answering"), "{said}");
    // The storage answers again, and time passes: the failed read is not made again by itself.
    host.storage_down = false;
    let asked = host.storage_asks;
    broker::set_now(600_000);
    host.settle();
    assert_eq!(host.storage_asks, asked, "a failed read is not made again by itself");
    assert!(host.items(a).is_empty());
    // "Try again": the view opens the query anew, and the read is made.
    host.withdraw(a);
    let a = host.open(asks.request("{}"));
    let said = asks.read(&host.last(a).expect("the answer").answer);
    assert_eq!(said["data"], json!({ "user": "alice", "requests": [] }), "{said}");
    let l = host.open(list.request("{}"));
    assert_eq!(list.read(&host.last(l).unwrap().answer)["data"]["status"]["contacts"], json!(1));
}

// ---- the page's own queries

fn kept(name: &str, bytes: &[u8]) {
    let file = format!("{}/../ui/src/fixtures/{name}.bin", env!("CARGO_MANIFEST_DIR"));
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(&file, bytes).unwrap();
    }
    assert_eq!(
        std::fs::read(&file).unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)")),
        bytes,
        "{name}: what the plugin says changed; write the file again and run the page's tests"
    );
}

/// The queries this app's own page ships (`ui/src/queries/*.graphql`,
/// prepared when the page is built) and what the plugin answers them: the
/// request's bytes and the answers of a played session are kept as files
/// beside the page's tests (`ui/src/fixtures/`), which make the same
/// request bytes with the page's own tools and read these very answers.
/// A change of the plugin's answers fails here until the files are
/// written again (`PSIO_WRITE_FIXTURES=1`). Bytes stay bytes from the
/// plugin to the view.
#[test]
fn the_pages_queries_and_what_the_plugin_answers_them() {
    let mut host = Host::start("alice");
    broker::set_now(1_796_947_200_000);
    host.names = Some(vec![("bob", "Robert B.")]);
    let (status, contacts, contact, permissions) = (
        Prepared::new(include_str!("../../ui/src/queries/status.graphql")),
        Prepared::new(include_str!("../../ui/src/queries/contacts.graphql")),
        Prepared::new(include_str!("../../ui/src/queries/contact.graphql")),
        Prepared::new(include_str!("../../ui/src/queries/permissions.graphql")),
    );
    let listed = r#"{"first":20,"prefix":""}"#;
    kept("status.request", &status.request("{}"));
    kept("contacts.request", &contacts.request(listed));
    kept("contact.request", &contact.request(r#"{"account":"bob"}"#));
    kept("permissions.request", &permissions.request("{}"));
    host.add("bob", "Buddy");
    let (s, l, c, p) = (
        host.open(status.request("{}")),
        host.open(contacts.request(listed)),
        host.open(contact.request(r#"{"account":"bob"}"#)),
        host.open(permissions.request("{}")),
    );
    let mut said = |query: &Prepared, request: u64, name: &str| {
        let item = host.last(request).expect("an answer");
        let read = query.read(&item.answer);
        assert_eq!(read["errors"], serde_json::Value::Null, "{read}");
        kept(name, &item.answer);
        read
    };
    let read = said(&status, s, "status.answer");
    assert_eq!(read["data"]["status"]["contacts"], 1, "{read}");
    let read = said(&contacts, l, "contacts.answer");
    assert_eq!(read["data"]["contacts"]["rows"][0]["displayName"], "Robert B.", "{read}");
    assert_eq!(read["data"]["contacts"]["rows"][0]["addedAt"], 1_796_947_200u64, "{read}");
    let read = said(&contact, c, "contact.answer");
    assert_eq!(read["data"]["contact"]["nickname"], "Buddy", "{read}");
    let read = said(&permissions, p, "permissions.answer");
    assert_eq!(read["data"]["permissions"], json!([]), "{read}");
    // Another view of this device adds carol: the list's next answer.
    host.add("carol", "");
    let item = host.last(l).expect("the list after it");
    kept("contacts.added.answer", &item.answer);
    // Nobody: the field's failure, in a word.
    host.login("");
    let item = host.last(l).expect("nobody's answer");
    kept("contacts.nobody.answer", &item.answer);
}
