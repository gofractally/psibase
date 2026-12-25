//! The host the Contacts plugin's tests play: the plugin's persistent
//! tables, the one query the plugin makes of its own service (does an
//! account exist), PROFILES' PLUGIN (its live query, answered by Profiles'
//! own schema over what the test says Profiles has; and its
//! `request_permission`), and what the plugin sent its views and the
//! client. No node and no broker.
#![allow(dead_code)]

use contacts_client_plugin::__dispatcher as plugin;
use contacts_client_plugin::api::{Imported, Outcome};
use profiles_client_plugin::picture;
use profiles_client_plugin::query as profiles_query;
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK, VIEWS};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::Stamp;
use psibase_client_plugin::store::Store;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

pub const VIEW: &str = "contacts/view";

/// What the user decided, in Profiles, about Contacts reading profiles.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Profiles {
    /// Nothing yet, and Contacts has not asked.
    Undecided,
    /// Contacts asked; the request waits there.
    Asked,
    Allows,
    Declined,
}

/// A contact as the view's live query says it.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Contact {
    pub account: String,
    pub nickname: String,
    pub note: String,
    pub added_at: u64,
    pub display_name: String,
    pub bio: String,
    pub picture: String,
    pub picture_block: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub contacts: u32,
    pub profiles_on: bool,
    pub profiles_refused: bool,
    pub waiting: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asking {
    pub id: String,
    pub app: String,
    pub origin: String,
    pub what: String,
    pub text: String,
    pub asked_at: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
pub struct Granted {
    pub app: String,
    pub what: String,
    pub since: u64,
}

pub const ROW: &str = "account nickname note addedAt displayName bio picture pictureBlock";
pub const LIST: &str = "query($skip: Int!, $first: Int!, $prefix: String) { contacts(skip: $skip, first: $first, prefix: $prefix) { rows { account nickname note addedAt displayName bio picture pictureBlock } total } }";
pub const ONE: &str = "query($account: String!) { contact(account: $account) { account nickname note addedAt displayName bio picture pictureBlock } }";
pub const STATUS: &str = "{ status { contacts profilesOn profilesRefused waiting } }";
pub const REQUESTS: &str = "{ requests { id app origin what text askedAt } }";
pub const REQUEST: &str =
    "query($id: String!) { request(id: $id) { id app origin what text askedAt } }";
pub const PERMISSIONS: &str = "{ permissions { app what since } }";

pub struct Host {
    pub store: Store,
    /// THE DEVICE'S ROWS, where this host is one of several of the same
    /// user on one device (each frame of an app its own host): the
    /// plugin's tables are kept there, and `store` is not used.
    pub device: Option<Arc<Mutex<Store>>>,
    /// The accounts of the network.
    pub accounts: Vec<String>,
    /// What the user decided in Profiles about Contacts.
    pub profiles: Profiles,
    /// Whether Profiles says its answers are kept current.
    pub profiles_followed: bool,
    /// The block Profiles' answers are as of.
    pub profiles_block: u32,
    /// The live queries the plugin has open on Profiles' plugin: (request, query).
    pub profile_queries: Vec<(u64, Vec<u8>)>,
    /// How many live queries the plugin opened on Profiles' plugin, ever,
    /// and how many accounts each named.
    pub profile_opens: Vec<usize>,
    /// How often the plugin asked Profiles for the permission in so many words.
    pub permission_asks: usize,
    /// Every other request to Profiles' plugin, by method: none is made.
    pub profile_calls: Vec<String>,
    /// The queries the plugin had the host make of its service.
    pub queries: Vec<String>,
    /// `present` and `dismiss` as they came: (method, route or "", request id).
    pub told: Vec<(String, String, String)>,
    /// What the plugin told its views (an event of the plugin's), by name.
    pub events: Vec<String>,
    /// The tables the plugin had the host read whole, in order.
    pub ranges: Vec<String>,
    /// The single rows the plugin had the host read, by table.
    pub gets: Vec<String>,
    /// The host does not answer a write of the plugin's tables until
    /// `release_writes`.
    pub hold_writes: bool,
    pub held_writes: Vec<Envelope>,
    /// The host does not answer a read of a whole table when it is asked:
    /// `release_ranges` answers it, with the rows AS THEY WERE WHEN IT WAS
    /// ASKED (a read that is under way while the rows change).
    pub hold_ranges: bool,
    held_ranges: Vec<(u64, Vec<u8>)>,
    /// The items of the streams that are open, by request.
    pub items: BTreeMap<u64, Vec<Live>>,
    /// The replies that came, by the request they answer.
    pub replies: BTreeMap<u64, Envelope>,
    next: u64,
}

impl Host {
    pub fn start() -> Host {
        Host::start_with(Store::default())
    }

    /// The plugin as new, over what the host kept. (What the plugin holds
    /// in memory is its thread's: a test that starts it again does so on
    /// another thread.)
    pub fn start_with(store: Store) -> Host {
        Host::start_as("alice", store)
    }

    pub fn start_as(user: &str, store: Store) -> Host {
        Host::start_over(user, store, None)
    }

    /// A host of `user` that keeps the plugin's tables in `device`, as
    /// every other host of that user on the device does.
    pub fn start_on(user: &str, device: Arc<Mutex<Store>>) -> Host {
        Host::start_over(user, Store::default(), Some(device))
    }

    fn start_over(user: &str, store: Store, device: Option<Arc<Mutex<Store>>>) -> Host {
        broker::reset();
        let mut host = Host {
            store,
            device,
            accounts: ["alice", "bob", "carol", "dave", "erin", "shop"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            profiles: Profiles::Undecided,
            profiles_followed: true,
            profiles_block: 40,
            profile_queries: Vec::new(),
            profile_opens: Vec::new(),
            permission_asks: 0,
            profile_calls: Vec::new(),
            queries: Vec::new(),
            told: Vec::new(),
            events: Vec::new(),
            ranges: Vec::new(),
            gets: Vec::new(),
            hold_writes: false,
            held_writes: Vec::new(),
            hold_ranges: false,
            held_ranges: Vec::new(),
            items: BTreeMap::new(),
            replies: BTreeMap::new(),
            next: 10,
        };
        broker::login(plugin, user, "contacts", "c0ffee");
        host.serve(None);
        host
    }

    /// The rows the plugin's tables are kept in.
    fn rows<R>(&mut self, of: impl FnOnce(&mut Store) -> R) -> R {
        match &self.device {
            Some(device) => of(&mut device.lock().unwrap()),
            None => of(&mut self.store),
        }
    }

    /// THE HOST'S WORD THAT A KEPT TABLE CHANGED UNDER THE PLUGIN: another
    /// host of the user on this device kept a write of `table`.
    pub fn table_changed(&mut self, table: &str, keys: Vec<Vec<u8>>) {
        let change = psibase_client_plugin::table::Changed {
            table: table.to_string(),
            keys,
        };
        broker::notification(
            plugin,
            HOST,
            psibase_client_plugin::table::CHANGED,
            psio::to_pssz(&change),
        );
        self.serve(None);
    }

    /// `{ a0: exists(account: "bob") a1: … }` answered from `accounts`.
    fn answer_query(&mut self, query: &str) -> String {
        let mut fields = Vec::new();
        for (i, part) in query.split("exists(account: \"").skip(1).enumerate() {
            let name = part.split('"').next().unwrap();
            fields.push(format!(
                "\"a{i}\":{}",
                self.accounts.iter().any(|a| a == name)
            ));
        }
        self.queries.push(query.to_string());
        format!("{{\"data\":{{{}}}}}", fields.join(","))
    }

    /// PROFILES HAS THIS of `account` from now on (in its plugin's own
    /// memory, which its schema answers from). The open queries are told
    /// with `profiles_say`.
    pub fn profile(&mut self, account: &str, name: &str, bio: &str, picture: bool) {
        self.profiles_block += 1;
        let block = Some(Stamp {
            number: self.profiles_block,
            id: "ab".repeat(32),
        });
        let words = picture::begin(picture::Change {
            words: Some(profiles_client_plugin::api::Words {
                display_name: name.to_string(),
                bio: bio.to_string(),
            }),
            ..picture::Change::default()
        });
        picture::confirm(words, account, block.clone());
        if picture {
            self.profiles_block += 1;
            let set = picture::begin(picture::Change {
                picture: Some(picture::PictureChange::Set {
                    content_type: "image/png".to_string(),
                    image: vec![1, 2, 3],
                }),
                ..picture::Change::default()
            });
            picture::confirm(
                set,
                account,
                Some(Stamp {
                    number: self.profiles_block,
                    id: "ab".repeat(32),
                }),
            );
        }
    }

    /// What Profiles' plugin answers the query now.
    fn profiles_answer(&self, query: &[u8]) -> Live {
        let row = |since: u64| profiles_client_plugin::api::live::Granted {
            app: "contacts".to_string(),
            what: "profiles".to_string(),
            since,
        };
        let mut decisions = profiles_query::Decisions::default();
        match self.profiles {
            Profiles::Undecided => {}
            Profiles::Asked => decisions
                .asked
                .push(profiles_client_plugin::api::live::Asking {
                    id: "contacts-1".to_string(),
                    app: "contacts".to_string(),
                    origin: "contacts".to_string(),
                    what: "profiles".to_string(),
                    asked_at: 1_700_000_000,
                    ..Default::default()
                }),
            Profiles::Allows => decisions.granted.push(row(1_700_000_000)),
            Profiles::Declined => decisions.declined.push(row(1_700_000_000)),
        }
        let root = profiles_query::Root::new(
            profiles_query::Caller::App("contacts".to_string()),
            "alice".to_string(),
            Some(decisions),
        );
        Live {
            block: self.profiles_block,
            pending: false,
            followed: self.profiles_followed,
            answer: psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default()),
        }
    }

    /// Profiles' plugin answers every query the plugin has open on it
    /// again, with what it has now.
    pub fn profiles_say(&mut self) {
        for (request, query) in self.profile_queries.clone() {
            let item = self.profiles_answer(&query);
            broker::reply(plugin, request, NEXT, psio::to_pssz(&item));
        }
        self.serve(None);
    }

    /// Every query the plugin has open on Profiles' plugin ends, by itself.
    pub fn profiles_end(&mut self) {
        for (request, _) in std::mem::take(&mut self.profile_queries) {
            broker::reply(
                plugin,
                request,
                ERROR,
                psio::to_pssz(&"the plugin was started again".to_string()),
            );
        }
        self.serve(None);
    }

    pub fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..2000 {
            let out = broker::sent();
            if out.is_empty() {
                return reply;
            }
            for envelope in out {
                if let Some(answered) = envelope.in_reply_to {
                    if envelope.method == NEXT {
                        self.items
                            .entry(answered)
                            .or_default()
                            .push(psio::from_pssz(&envelope.body).unwrap());
                    } else if request == Some(answered) {
                        reply = Some(envelope);
                    } else {
                        self.replies.insert(answered, envelope);
                    }
                    continue;
                }
                if envelope.to == VIEWS {
                    self.events.push(envelope.method.clone());
                }
                // (The plugin let go of a query it had open on Profiles.)
                if envelope.to == HOST && envelope.method == CANCEL {
                    let gone: u64 = psio::from_pssz(&envelope.body).unwrap();
                    self.profile_queries.retain(|(request, _)| *request != gone);
                    continue;
                }
                if envelope.request == 0 {
                    continue;
                }
                // Another app's plugin, through the broker: only Profiles is asked.
                if envelope.to == "profiles" {
                    match envelope.method.as_str() {
                        "live" => {
                            let (query,): (Vec<u8>,) = psio::from_pssz(&envelope.body).unwrap();
                            let item = self.profiles_answer(&query);
                            self.profile_opens
                                .push(asked_accounts(&query, &item.answer));
                            self.profile_queries.push((envelope.request, query));
                            broker::reply(plugin, envelope.request, NEXT, psio::to_pssz(&item));
                        }
                        "request_permission" => {
                            self.permission_asks += 1;
                            let (method, body) = match self.profiles {
                                Profiles::Allows => (OK, Vec::new()),
                                Profiles::Declined => (
                                    ERROR,
                                    psio::to_pssz(
                                        &"declined: you did not let contacts read profiles"
                                            .to_string(),
                                    ),
                                ),
                                _ => {
                                    self.profiles = Profiles::Asked;
                                    (ERROR, psio::to_pssz(&"needs-user: profiles contacts-1: whether contacts may read profiles is yours to decide, in profiles".to_string()))
                                }
                            };
                            broker::reply(plugin, envelope.request, method, body);
                            // (Its open queries say that a request waits now.)
                            for (request, query) in self.profile_queries.clone() {
                                let item = self.profiles_answer(&query);
                                broker::reply(plugin, request, NEXT, psio::to_pssz(&item));
                            }
                        }
                        other => {
                            self.profile_calls.push(other.to_string());
                            broker::reply(
                                plugin,
                                envelope.request,
                                ERROR,
                                psio::to_pssz(&format!("the plugin asked Profiles for {other}")),
                            );
                        }
                    }
                    continue;
                }
                assert_eq!(
                    envelope.to, HOST,
                    "the plugin sent a request to {}",
                    envelope.to
                );
                if self.hold_writes && envelope.method == "table_apply" {
                    self.held_writes.push(envelope);
                    continue;
                }
                let body = match envelope.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        self.gets.push(a.table.clone());
                        psio::to_pssz(&self.rows(|rows| rows.get(&a.table, &a.key)))
                    }
                    "table_range" => {
                        let a: args::table_range = psio::from_pssz(&envelope.body).unwrap();
                        self.ranges.push(a.table.clone());
                        let rows = psio::to_pssz(
                            &self.rows(|rows| rows.range(&a.table, &a.page)).unwrap(),
                        );
                        if self.hold_ranges {
                            self.held_ranges.push((envelope.request, rows));
                            continue;
                        }
                        rows
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.rows(|rows| rows.apply(&a.writes)))
                    }
                    "query" => {
                        let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body).unwrap();
                        psio::to_pssz(&self.answer_query(&query).into_bytes())
                    }
                    "present" => {
                        let a: args::present = psio::from_pssz(&envelope.body).unwrap();
                        self.told.push(("present".to_string(), a.route, a.request));
                        Vec::new()
                    }
                    "dismiss" => {
                        let a: args::dismiss = psio::from_pssz(&envelope.body).unwrap();
                        self.told
                            .push(("dismiss".to_string(), String::new(), a.request));
                        Vec::new()
                    }
                    "dismiss_to" => {
                        let a: args::dismiss_to = psio::from_pssz(&envelope.body).unwrap();
                        self.told.push((
                            "dismiss_to".to_string(),
                            format!("{}{}", a.asker, a.back),
                            a.request,
                        ));
                        Vec::new()
                    }
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// The host answers the writes it held (`hold_writes`), in order.
    pub fn release_writes(&mut self) {
        self.hold_writes = false;
        for envelope in std::mem::take(&mut self.held_writes) {
            let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
            let applied = self.rows(|rows| rows.apply(&a.writes));
            broker::reply(plugin, envelope.request, OK, psio::to_pssz(&applied));
        }
        self.serve(None);
    }

    /// The host answers the reads of whole tables it held (`hold_ranges`),
    /// in order, each with the rows as they were when it was asked.
    pub fn release_ranges(&mut self) {
        self.hold_ranges = false;
        for (request, rows) in std::mem::take(&mut self.held_ranges) {
            broker::reply(plugin, request, OK, rows);
        }
        self.serve(None);
    }

    /// Delivers a request of `from` on a chain of requests that `origin`'s
    /// view started. Its number.
    pub fn send(&mut self, origin: &str, from: &str, method: &str, body: Vec<u8>) -> u64 {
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
        if let Some(reply) = self.serve(Some(request)) {
            self.replies.insert(request, reply);
        }
        request
    }

    /// The reply to `request`, if it has come.
    pub fn reply(&mut self, request: u64) -> Option<Result<Vec<u8>, String>> {
        self.serve(None);
        self.replies.remove(&request).map(|reply| {
            if reply.method == OK {
                Ok(reply.body)
            } else {
                Err(psio::from_pssz::<String>(&reply.body).unwrap())
            }
        })
    }

    /// A request of `from` on a chain of requests that `origin`'s view started.
    pub fn call_on(
        &mut self,
        origin: &str,
        from: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        let request = self.send(origin, from, method, body);
        self.reply(request).expect("an answer")
    }

    /// A request of Contacts' own view.
    pub fn view(&mut self, method: &str, body: Vec<u8>) -> Vec<u8> {
        self.call_on("contacts", VIEW, method, body)
            .unwrap_or_else(|error| panic!("{method}: {error}"))
    }

    /// A request of another app's plugin, started by that app's view.
    pub fn app(&mut self, app: &str, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_on(app, app, method, body)
    }

    // ---- the view's live queries ----

    /// Contacts' own view opens a live query. Its number.
    pub fn open(&mut self, query: Vec<u8>) -> u64 {
        self.send("contacts", VIEW, "live", psio::to_pssz(&(query,)))
    }

    /// The items the live query `request` was answered with since last asked.
    pub fn items(&mut self, request: u64) -> Vec<Live> {
        self.serve(None);
        self.items.remove(&request).unwrap_or_default()
    }

    /// The one item that came since last asked.
    pub fn item(&mut self, request: u64) -> Live {
        let mut items = self.items(request);
        assert_eq!(items.len(), 1, "one answer: {items:?}");
        items.remove(0)
    }

    /// The asker lets go of the live query.
    pub fn withdraw(&mut self, request: u64) {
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
        self.serve(None);
    }

    /// What a query the view has open now says LAST, read as the GraphQL
    /// response it is, with the item; the query is let go of again. (The
    /// first answer never waits for Profiles; the last has what Profiles
    /// said meanwhile.)
    pub fn now_item(&mut self, text: &str, values: &str) -> (Live, serde_json::Value) {
        let prepared = Prepared::new(text);
        let query = self.open(prepared.request(values));
        let item = self.items(query).pop().expect("an answer");
        self.withdraw(query);
        let read = prepared.read(&item.answer);
        (item, read)
    }

    pub fn now(&mut self, text: &str, values: &str) -> serde_json::Value {
        self.now_item(text, values).1
    }

    pub fn add(&mut self, account: &str, nickname: &str, note: &str) -> Outcome {
        psio::from_pssz(&self.view("add", three(account, nickname, note))).unwrap()
    }

    pub fn edit(&mut self, account: &str, nickname: &str, note: &str) -> Outcome {
        psio::from_pssz(&self.view("edit", three(account, nickname, note))).unwrap()
    }

    pub fn remove(&mut self, account: &str) -> Outcome {
        psio::from_pssz(&self.view("remove", one(account))).unwrap()
    }

    /// A window of the list (or of what `prefix` finds), and how many there are in all.
    pub fn window(&mut self, skip: u32, first: u32, prefix: Option<&str>) -> (Vec<Contact>, u32) {
        let values = serde_json::json!({ "skip": skip, "first": first, "prefix": prefix });
        let answer = self.now(LIST, &values.to_string());
        let page = &answer["data"]["contacts"];
        assert!(!page.is_null(), "{answer}");
        (
            serde_json::from_value(page["rows"].clone()).unwrap(),
            page["total"].as_u64().unwrap() as u32,
        )
    }

    pub fn list(&mut self) -> Vec<Contact> {
        self.window(0, 100, None).0
    }

    /// The list as "name shown/account".
    pub fn shown(&mut self) -> Vec<String> {
        self.list()
            .iter()
            .map(|c| format!("{}/{}", c.nickname, c.account))
            .collect()
    }

    pub fn contact(&mut self, account: &str) -> Option<Contact> {
        let values = serde_json::json!({ "account": account });
        serde_json::from_value(self.now(ONE, &values.to_string())["data"]["contact"].clone())
            .unwrap()
    }

    pub fn resolve(&mut self, text: &str) -> Option<String> {
        psio::from_pssz(&self.view("resolve", one(text))).unwrap()
    }

    pub fn export(&mut self) -> String {
        psio::from_pssz(&self.view("export_list", psio::to_pssz(&()))).unwrap()
    }

    pub fn import(&mut self, text: &str, replace: bool) -> Imported {
        psio::from_pssz(&self.view("import_list", psio::to_pssz(&(text.to_string(), replace))))
            .unwrap()
    }

    pub fn status(&mut self) -> Status {
        serde_json::from_value(self.now(STATUS, "{}")["data"]["status"].clone()).unwrap()
    }

    pub fn requests(&mut self) -> Vec<Asking> {
        serde_json::from_value(self.now(REQUESTS, "{}")["data"]["requests"].clone()).unwrap()
    }

    pub fn permissions(&mut self) -> Vec<Granted> {
        serde_json::from_value(self.now(PERMISSIONS, "{}")["data"]["permissions"].clone()).unwrap()
    }

    /// "Show them" / "Stop showing them": done, or Profiles' refusal.
    pub fn show_profiles(&mut self, on: bool) -> Result<Vec<u8>, String> {
        self.call_on("contacts", VIEW, "show_profiles", psio::to_pssz(&(on,)))
    }

    /// The events the plugin told its views since last asked, by name.
    pub fn events(&mut self, name: &str) -> usize {
        std::mem::take(&mut self.events)
            .iter()
            .filter(|e| *e == name)
            .count()
    }

    /// How often the plugin had the host read `table` whole since last asked.
    pub fn ranged(&mut self, table: &str) -> usize {
        let count = self.ranges.iter().filter(|t| *t == table).count();
        self.ranges.retain(|t| t != table);
        count
    }
}

/// How many accounts a query the plugin opened on Profiles names: its
/// answer has one entry for each (or none at all where it may not read:
/// then the query is run once more as one who may).
fn asked_accounts(query: &[u8], answer: &[u8]) -> usize {
    let shown = Prepared::of(
        profiles_client_plugin::api::live::SCHEMA,
        "query($accounts: [String!]!) { permission(what: \"profiles\") { state } profiles(accounts: $accounts) { account displayName bio picture pictureBlock } }",
    );
    let count = |answer: &[u8]| {
        shown.read(answer)["data"]["profiles"]
            .as_array()
            .map(Vec::len)
    };
    count(answer).unwrap_or_else(|| {
        let root = profiles_query::Root::new(
            profiles_query::Caller::Own,
            "alice".to_string(),
            Some(profiles_query::Decisions::default()),
        );
        count(&psio::graphql::service::answer(
            &root,
            query,
            &psio::graphql::Limits::default(),
        ))
        .expect("the plugin's query of Profiles")
    })
}

pub fn one(a: &str) -> Vec<u8> {
    psio::to_pssz(&(a.to_string(),))
}

pub fn three(a: &str, b: &str, c: &str) -> Vec<u8> {
    psio::to_pssz(&(a.to_string(), b.to_string(), c.to_string()))
}

pub fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// A query prepared against the schema the plugin publishes, as a view
/// has it when it is built; here, with the compiler at hand.
pub struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    pub fn new(text: &str) -> Prepared {
        Prepared::of(contacts_client_plugin::api::live::SCHEMA, text)
    }

    pub fn of(schema: &[u8], text: &str) -> Prepared {
        let schema = psio::graphql::GqlSchema::from_bytes(schema).expect("the published schema");
        let query = psio::graphql::Query::prepare(
            &schema,
            text,
            None,
            &psio::graphql::Variables::new(),
            None,
        )
        .unwrap_or_else(|e| panic!("{text}: {e:?}"));
        Prepared { schema, query }
    }

    /// The request's bytes, with these values of its parameters (JSON).
    pub fn request(&self, values: &str) -> Vec<u8> {
        let values = psio::graphql::variables_from_json(values).unwrap();
        self.query.request(&self.schema, &values, None).unwrap()
    }

    /// What an answer says, as the GraphQL response it is.
    pub fn read(&self, answer: &[u8]) -> serde_json::Value {
        serde_json::from_str(
            &self
                .query
                .response_json(&self.schema, None, answer)
                .unwrap(),
        )
        .unwrap()
    }
}
