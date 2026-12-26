//! The host of the live-query tests: the broker's messages delivered by
//! hand (`rt::testing`), the live queries a view has open, the node's
//! answers given by the test, the service's UI events as a subscriber is
//! sent them, and queries prepared against the schema the plugin
//! publishes.
#![allow(dead_code)]

use appstore_client_plugin::__dispatcher as plugin;
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::Connection;
use std::cell::RefCell;
use std::collections::BTreeMap;

pub const VIEW: &str = "appstore/view";
pub const APP: &str = "appstore";

thread_local! {
    static OUT: RefCell<Vec<Envelope>> = RefCell::default();
    static ITEMS: RefCell<BTreeMap<u64, Vec<Live>>> = RefCell::default();
    static ENDED: RefCell<BTreeMap<u64, String>> = RefCell::default();
    static STORE: RefCell<BTreeMap<(String, Vec<u8>), Vec<u8>>> = RefCell::default();
    static FILES: RefCell<Files> = RefCell::default();
}

/// THE FILES APP'S PLUGIN AND THE HOST'S SHARED TRANSACTIONS, played: what
/// Files' plugin answers the store's plugin, what it was asked, and what
/// became of each transaction the store's plugin opened.
#[derive(Debug, Clone)]
pub struct Files {
    /// What `app_grant_into` answers: the bytes granted (then `ipfs.grant`
    /// is in the transaction), or a failure as its plugin words it.
    pub grant: Result<u64, String>,
    /// What `app_revoke_into` answers; `Ok(true)`: it added `ipfs.revoke`.
    pub revoke: Result<bool, String>,
    /// Every call of Files' plugin: (method, transaction, app, min).
    pub asked: Vec<(String, u64, String, u64)>,
    /// The transactions that are open: handle -> the actions in it.
    pub open: BTreeMap<u64, Vec<String>>,
    /// The transactions that were submitted: the actions of each.
    pub submitted: Vec<Vec<String>>,
    /// How many were dropped unsent.
    pub dropped: usize,
    /// What the chain says to the next submit, if it refuses it.
    pub refuses: Option<String>,
    /// What this plugin added, WITH ITS WORD, to a transaction it did not open (the Files plugin asked it
    /// into one): (handle, the word as a number, the action).
    pub joined: Vec<(u64, u8, String)>,
    next: u64,
}

impl Default for Files {
    fn default() -> Files {
        Files {
            grant: Ok(262_144),
            revoke: Ok(true),
            asked: Vec::new(),
            open: BTreeMap::new(),
            submitted: Vec::new(),
            dropped: 0,
            refuses: None,
            joined: Vec::new(),
            next: 100,
        }
    }
}

/// What the played Files plugin and the transactions are now.
pub fn files() -> Files {
    FILES.with(|f| f.borrow().clone())
}

/// Changes what the played Files plugin answers.
pub fn files_set(change: impl FnOnce(&mut Files)) {
    FILES.with(|f| change(&mut f.borrow_mut()))
}

/// An action as these tests name it: the store's `add` and `remove` with the app they are of (`add:chat`).
pub fn named(action: &host::Action) -> String {
    match action.method.as_str() {
        "add" | "remove" => {
            let (app,): (psibase::AccountNumber,) = psio::from_pssz(&action.data).unwrap();
            format!("{}:{app}", action.method)
        }
        other => other.to_string(),
    }
}

/// Serves the shared transactions and the calls of Files' plugin the
/// store's plugin sent; whether there was any.
fn serve_files() -> bool {
    let mut any = false;
    for e in take("tx_add_allowed") {
        any = true;
        let add = psio::from_pssz::<args::tx_add_allowed>(&e.body).unwrap();
        FILES.with(|f| {
            let mut f = f.borrow_mut();
            for action in &add.actions {
                f.joined.push((add.handle, add.how, named(action)));
            }
        });
        reply(e.request, OK, Vec::new());
    }
    for e in take("tx_open") {
        any = true;
        let handle = FILES.with(|f| {
            let mut f = f.borrow_mut();
            f.next += 1;
            let handle = f.next;
            f.open.insert(handle, Vec::new());
            handle
        });
        reply(e.request, OK, psio::to_pssz(&handle));
    }
    for e in take("tx_add") {
        any = true;
        let add = psio::from_pssz::<args::tx_add>(&e.body).unwrap();
        FILES.with(|f| {
            let mut f = f.borrow_mut();
            let actions = f.open.get_mut(&add.handle).expect("an open transaction");
            actions.extend(add.actions.iter().map(named));
        });
        reply(e.request, OK, Vec::new());
    }
    for method in ["app_grant_into", "app_revoke_into"] {
        for e in take(method) {
            any = true;
            assert_eq!(e.to, "ipfs", "asked of the Files app's plugin");
            let answer: Result<Vec<u8>, String> = FILES.with(|f| {
                let mut f = f.borrow_mut();
                if method == "app_grant_into" {
                    let (tx, app, min): (u64, String, u64) = psio::from_pssz(&e.body).unwrap();
                    f.asked.push((method.to_string(), tx, app, min));
                    let granted = f.grant.clone()?;
                    f.open
                        .get_mut(&tx)
                        .expect("an open transaction")
                        .push("ipfs.grant".into());
                    Ok(psio::to_pssz(&granted))
                } else {
                    let (tx, app): (u64, String) = psio::from_pssz(&e.body).unwrap();
                    f.asked.push((method.to_string(), tx, app, 0));
                    if f.revoke.clone()? {
                        f.open
                            .get_mut(&tx)
                            .expect("an open transaction")
                            .push("ipfs.revoke".into());
                    }
                    Ok(Vec::new())
                }
            });
            match answer {
                Ok(body) => reply(e.request, OK, body),
                Err(why) => reply(e.request, ERROR, psio::to_pssz(&why)),
            }
        }
    }
    for e in take("tx_submit") {
        any = true;
        let handle = psio::from_pssz::<args::tx_submit>(&e.body).unwrap().handle;
        let refused = FILES.with(|f| {
            let mut f = f.borrow_mut();
            let actions = f.open.remove(&handle).expect("an open transaction");
            let refused = f.refuses.take();
            if refused.is_none() {
                f.submitted.push(actions);
            }
            refused
        });
        match refused {
            None => reply(e.request, OK, psio::to_pssz(&host::Applied::default())),
            Some(why) => reply(e.request, ERROR, psio::to_pssz(&why)),
        }
    }
    for e in take("tx_drop") {
        any = true;
        let handle = psio::from_pssz::<args::tx_drop>(&e.body).unwrap().handle;
        FILES.with(|f| {
            let mut f = f.borrow_mut();
            f.open.remove(&handle).expect("an open transaction");
            f.dropped += 1;
        });
        reply(e.request, OK, Vec::new());
    }
    any
}

fn query_text(e: &Envelope) -> String {
    String::from_utf8(
        psio::from_pssz::<args::query>(&e.body)
            .unwrap()
            .request
            .body,
    )
    .unwrap()
}

/// Runs the plugin until it waits, filing what it sent.
pub fn settle() {
    broker::tick();
    loop {
        let sent = broker::sent();
        if sent.is_empty() {
            return;
        }
        file(sent);
    }
}

fn file(sent: Vec<Envelope>) {
    for e in sent {
        // (This host has no read for a block: the plugin then asks with a
        // plain query, which a test answers.)
        if e.method == "read_at" || e.method == "read" {
            broker::reply(
                plugin,
                e.request,
                ERROR,
                psio::to_pssz(&"no such method: read".to_string()),
            );
            continue;
        }
        // The host's storage, served as a host does.
        if e.to == HOST && e.in_reply_to.is_none() && e.request != 0 {
            match e.method.as_str() {
                "table_get" => {
                    let get = psio::from_pssz::<args::table_get>(&e.body).unwrap();
                    let row = STORE.with(|s| s.borrow().get(&(get.table, get.key)).cloned());
                    broker::reply(plugin, e.request, OK, psio::to_pssz(&row));
                    continue;
                }
                "table_range" => {
                    broker::reply(
                        plugin,
                        e.request,
                        OK,
                        psio::to_pssz(&Connection::<Vec<u8>>::default()),
                    );
                    continue;
                }
                "table_apply" => {
                    for write in psio::from_pssz::<args::table_apply>(&e.body)
                        .unwrap()
                        .writes
                    {
                        STORE.with(|s| match write.value {
                            Some(value) => {
                                s.borrow_mut().insert((write.table, write.key), value);
                            }
                            None => {
                                s.borrow_mut().remove(&(write.table, write.key));
                            }
                        });
                    }
                    broker::reply(plugin, e.request, OK, psio::to_pssz(&true));
                    continue;
                }
                _ => {}
            }
        }
        match (e.in_reply_to, e.method.as_str()) {
            (Some(request), NEXT) => {
                let item = psio::from_pssz::<Live>(&e.body).expect("a live query's item");
                ITEMS.with(|i| i.borrow_mut().entry(request).or_default().push(item));
            }
            (Some(request), ERROR) if e.to != HOST => {
                let why = psio::from_pssz::<String>(&e.body).unwrap_or_default();
                ENDED.with(|x| x.borrow_mut().insert(request, why));
            }
            _ => OUT.with(|o| o.borrow_mut().push(e)),
        }
    }
}

/// What the plugin sent by `method` and nobody took yet.
pub fn take(method: &str) -> Vec<Envelope> {
    settle();
    OUT.with(|o| {
        let mut out = o.borrow_mut();
        let (taken, rest) = out.drain(..).partition(|e| e.method == method);
        *out = rest;
        taken
    })
}

/// A new client with `user` signed in ("": a visitor), with nothing asked yet.
pub fn start(user: &str) {
    broker::reset();
    OUT.with(|o| o.borrow_mut().clear());
    ITEMS.with(|i| i.borrow_mut().clear());
    ENDED.with(|x| x.borrow_mut().clear());
    STORE.with(|s| s.borrow_mut().clear());
    FILES.with(|f| *f.borrow_mut() = Files::default());
    login(user);
}

/// The requests of the subscriptions to the service the plugin asked for
/// and nobody took yet.
pub fn subscriptions() -> Vec<u64> {
    take("subscribe").into_iter().map(|e| e.request).collect()
}

/// The plugin's one subscription to its service.
pub fn subscription() -> u64 {
    let found = subscriptions();
    assert_eq!(found.len(), 1, "one subscription");
    found[0]
}

/// `user` signs in at the same client.
pub fn login(user: &str) {
    broker::login(plugin, user, APP, "c0ffee");
    settle();
}

/// The node's next word on the subscription: `block`, with these events
/// (each the body a subscriber is sent).
pub fn block(subscription: u64, block: u32, events: Vec<Vec<u8>>) {
    let update = host::Update {
        block,
        answer: (block == 40).then(|| br#"{"data":{"categories":[]}}"#.to_vec()),
        events,
        time: None,
    };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    settle();
}

pub fn reply(request: u64, method: &str, body: Vec<u8>) {
    broker::reply(plugin, request, method, body);
    settle();
}

/// The queries the plugin asked of the node and nobody answered yet.
pub fn queries() -> Vec<(u64, String)> {
    take("query")
        .into_iter()
        .map(|e| (e.request, query_text(&e)))
        .collect()
}

/// The node's answer to a query: these members of `data`.
pub fn data(members: &str) -> Vec<u8> {
    psio::to_pssz(&format!(r#"{{"data":{{{members}}}}}"#).into_bytes())
}

/// A UI event of the service as a subscriber is sent it.
pub fn event(event: appstore::ui::AppStoreUi) -> Vec<u8> {
    use psibase::UiEvents;
    let bit = 1u64 << event.ui_event_bit();
    let data = event.into_data();
    let mut body = Vec::new();
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(
        &psibase::AccountNumber::from_exact(APP)
            .unwrap()
            .value
            .to_le_bytes(),
    );
    body.extend_from_slice(&((1u64 << 56) | bit).to_le_bytes());
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&data);
    body
}

pub fn account(name: &str) -> psibase::AccountNumber {
    psibase::AccountNumber::from_exact(name).unwrap()
}

/// This app's own view opens a live query, as request `request`.
pub fn open(request: u64, query: Vec<u8>) -> u64 {
    open_as(request, VIEW, APP, query)
}

pub fn open_as(request: u64, from: &str, origin: &str, query: Vec<u8>) -> u64 {
    ITEMS.with(|i| i.borrow_mut().remove(&request));
    ENDED.with(|x| x.borrow_mut().remove(&request));
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request,
            from: from.to_string(),
            origin: Some(origin.to_string()),
            method: "live".to_string(),
            body: psio::to_pssz(&(query,)),
            ..Envelope::default()
        },
        plugin,
    );
    settle();
    request
}

/// The answers the query was given since they were last taken.
pub fn items(request: u64) -> Vec<Live> {
    settle();
    ITEMS.with(|i| i.borrow_mut().remove(&request).unwrap_or_default())
}

/// Why the live query ended, if it has.
pub fn ended(request: u64) -> Option<String> {
    settle();
    ENDED.with(|x| x.borrow().get(&request).cloned())
}

/// The view lets go of a live query.
pub fn withdraw(request: u64) {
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
    settle();
}

/// A query prepared against the schema the plugin publishes, as a view
/// has it when it is built; here, with the compiler at hand.
pub struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    pub fn new(text: &str) -> Prepared {
        let schema = psio::graphql::GqlSchema::from_bytes(include_bytes!("../../api/schema.bin"))
            .expect("the published schema");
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

/// A call of this app's own view, as request `request`.
pub fn call(request: u64, method: &str, body: Vec<u8>) {
    call_from(request, VIEW, APP, method, body)
}

/// A call from `from` (a view `<app>/view`, or an app's plugin `<app>`), on a chain `origin`'s view started.
pub fn call_from(request: u64, from: &str, origin: &str, method: &str, body: Vec<u8>) {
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
    settle();
}

/// The plugin's answer to the call `request`, once it gave one: its words
/// if it failed.
pub fn answered(request: u64) -> Option<Result<Vec<u8>, String>> {
    settle();
    OUT.with(|o| {
        let mut out = o.borrow_mut();
        let at = out.iter().position(|e| e.in_reply_to == Some(request))?;
        let e = out.remove(at);
        Some(if e.method == OK {
            Ok(e.body)
        } else {
            Err(psio::from_pssz::<String>(&e.body).unwrap_or_default())
        })
    })
}

/// A card as the store's query service writes it.
pub fn card(account: &str, name: &str, added: u64, pre_added: bool) -> String {
    format!(
        r#"{{"account":"{account}","name":"{name}","line":"About {name}","category":"tools","icon":true,"banner":false,"version":"v1","control":"","added":{added},"preAdded":{pre_added},"published":1796860800,"updated":1796947200,"reviews":0,"rating":0}}"#
    )
}

/// An app's page as the store's query service writes it.
pub fn page(card: &str, mine: bool, my_review: &str) -> String {
    format!(
        r#"{{"card":{card},"developerName":"Makers","control":{{"kind":"","owner":null,"service":"auth-sig"}},"about":"It keeps a list.","shots":[1],"worksWith":[],"source":"","terms":"","mine":{mine},"rating":{{"reviews":0,"average":"","bars":[0,0,0,0,0]}},"myReview":{my_review},"minQuota":0,"quotaFault":""}}"#
    )
}

/// What the store's query service says an app's listing states of a
/// person's files: the members the plugin reads before an add.
pub fn stated(name: &str, min_quota: u64, quota_fault: &str) -> String {
    format!(
        r#""app":{{"card":{{"name":"{name}","preAdded":false}},"minQuota":{min_quota},"quotaFault":"{quota_fault}"}}"#
    )
}

/// The store's answer to the plugin's question whether an account's adds are on the chain
/// (`a0: added(account: "…", app: "…") a1: …`), from `there`: the (account, app) rows the chain has. None:
/// the query is not that question.
pub fn added_answer(query: &str, there: &[(&str, &str)]) -> Option<String> {
    if !query.contains(": added(account: ") {
        return None;
    }
    let answers: Vec<String> = query
        .split(": added(account: \"")
        .skip(1)
        .enumerate()
        .map(|(i, rest)| {
            let account = rest.split('"').next().unwrap();
            let app = rest
                .split("app: \"")
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap();
            format!(r#""a{i}":{}"#, there.contains(&(account, app)))
        })
        .collect();
    Some(answers.join(","))
}

/// A review as the store's query service writes it.
pub fn review(account: &str, stars: u8, text: &str) -> String {
    format!(
        r#"{{"account":"{account}","name":"","stars":{stars},"time":1796947200,"text":"{text}"}}"#
    )
}

/// What the store's query service answers `query`, from a test's `node`. Two questions the plugin asks of THE
/// ACCOUNT IT IS TOLD are answered here from what a node says of the one signed-in account, for the tests that
/// play one account (a test that plays two answers them itself, and is passed through):
/// - `cardsOf(account, first, after)`, the account's apps: one page made of what the node calls `myCards`;
/// - `added(account, app)` beside an app's page: what that page's `mine` says.
fn as_the_store(
    node: &dyn Fn(&str) -> Result<String, String>,
    query: &str,
) -> Result<String, String> {
    if query.contains("cardsOf(") {
        return match node(query) {
            Ok(own) if own.contains("\"cardsOf\"") => Ok(own),
            _ => {
                let said = node("query { myCards }")?;
                let json: serde_json::Value = serde_json::from_str(&format!("{{{said}}}")).unwrap();
                let edges: Vec<serde_json::Value> = json["myCards"]
                    .as_array()
                    .expect("myCards")
                    .iter()
                    .map(|card| serde_json::json!({ "node": card, "cursor": card["account"] }))
                    .collect();
                Ok(format!(
                    r#""cardsOf":{}"#,
                    serde_json::json!({ "edges": edges, "hasNextPage": false, "endCursor": "" })
                ))
            }
        };
    }
    let said = node(query)?;
    if query.contains(" added(account: ") && query.contains("app(account: ") {
        let json: serde_json::Value = serde_json::from_str(&format!("{{{said}}}")).unwrap();
        // (The member of the answer itself: a card has a member of that name too, the count.)
        if json.get("added").is_none() {
            let mine = json["app"]["mine"].as_bool().unwrap_or(false);
            return Ok(format!(r#"{said},"added":{mine}"#));
        }
    }
    Ok(said)
}

/// Plays the node until the plugin asks nothing more: every query is
/// answered by `node` (the members of its `data`, or a refusal), and a
/// transaction is applied. Returns the queries that were asked.
pub fn serve_with(node: &dyn Fn(&str) -> Result<String, String>) -> Vec<String> {
    let mut asked = Vec::new();
    for _ in 0..40 {
        let mut any = serve_files();
        for e in take("submit") {
            any = true;
            // (A transaction of the store's own alone: filed with the others, as what was sent.)
            let actions = psio::from_pssz::<args::submit>(&e.body).unwrap().actions;
            let refused = FILES.with(|f| {
                let mut f = f.borrow_mut();
                let refused = f.refuses.take();
                if refused.is_none() {
                    f.submitted.push(actions.iter().map(named).collect());
                }
                refused
            });
            match refused {
                None => reply(e.request, OK, psio::to_pssz(&host::Applied::default())),
                Some(why) => reply(e.request, ERROR, psio::to_pssz(&why)),
            }
        }
        for (request, query) in queries() {
            any = true;
            match as_the_store(node, &query) {
                Ok(members) => reply(request, OK, data(&members)),
                Err(why) => reply(request, ERROR, psio::to_pssz(&why)),
            }
            asked.push(query);
        }
        if !any {
            break;
        }
    }
    asked
}
