//! The host of the live-query tests: the broker's messages delivered by
//! hand (`rt::testing`), the live queries a view has open, and queries
//! prepared against the schema the plugin publishes.
#![allow(dead_code)]

use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::Connection;
use std::cell::RefCell;
use std::collections::BTreeMap;
use tokens_client_plugin::__dispatcher as plugin;
use tokens_core::events::{self, Audience, Event};

/// The played host's accounts (`account_names`, `account_of`): these
/// suites are not about names, so every name typed is a registered one.
#[path = "../played/mod.rs"]
mod played;

pub const VIEW: &str = "tokens/view";

pub fn account(name: &str) -> u64 {
    tokens_client_plugin::logic::account_value(name).unwrap()
}

/// An event as a subscriber is sent it: the body, with the emitting service
/// written in as the node does.
fn body(event: Event) -> Vec<u8> {
    let packed = events::pack(&Audience::Public, &event);
    let (_, body) = events::unpack(&packed).unwrap();
    let mut body = body.to_vec();
    body[2..10].copy_from_slice(&account("tokens").to_le_bytes());
    body
}

/// What the node answers the wallet query: alice holds 100.0000 psi.
pub const SNAPSHOT: &str = r#"{"data":{
  "mine":{"edges":[{"node":{"tokenId":1,"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0","amount":"1000000","terms":3,"orders":0,
    "token":{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}}}],
    "pageInfo":{"hasNextPage":false}},
  "heldByMe":{"edges":[],"pageInfo":{"hasNextPage":false}},
  "tokens":[]}}"#;

/// A token's totals as the node answers them, after 3 and after 4 transfers.
pub const STATS_3: &str = r#""tokenStats":{"transfers":"3","volume":"70000","custodyMoves":"0","custodyVolume":"0","holders":2,"issued":"10000000","retired":"0","day":20000},"token":{"precision":4}"#;
pub const STATS_4: &str = r#""tokenStats":{"transfers":"4","volume":"95000","custodyMoves":"0","custodyVolume":"0","holders":2,"issued":"10000000","retired":"0","day":20000},"token":{"precision":4}"#;

thread_local! {
    /// What the plugin sent and no helper has taken yet.
    static OUT: RefCell<Vec<Envelope>> = RefCell::default();
    /// The items of each open live query that were not asked for yet, and
    /// why each query that ended did.
    static ITEMS: RefCell<BTreeMap<u64, Vec<Live>>> = RefCell::default();
    static ENDED: RefCell<BTreeMap<u64, String>> = RefCell::default();
    /// What the plugin keeps with the host (its persistent tables), and
    /// what it asked the host to show the user.
    static STORE: RefCell<BTreeMap<(String, Vec<u8>), Vec<u8>>> = RefCell::default();
    static PRESENTED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// Rows ANOTHER PAGE of the same wallet writes just before the
    /// plugin's next writes reach the host ([`written_first`]): one for
    /// each coming `table_apply`, the first first.
    static FIRST: RefCell<Vec<(String, Vec<u8>, Vec<u8>)>> = RefCell::default();
    /// How many groups of writes the host REFUSED because a row was no
    /// longer what the plugin read ([`refused_writes`]).
    static REFUSED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// How many rows the plugin asked the host for, by key (`table_get`),
    /// of each of its kept tables.
    static TABLE_GETS: RefCell<BTreeMap<String, u32>> = RefCell::default();
    /// The host has the reads that say their block (`read`, `read_at`): a
    /// test answers each ([`reads`], [`stamped`]).
    static STAMPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The plugin's own read of the tokens the user issues is a test's to
    /// answer too ([`host_leaves_issued`]).
    static ISSUED_LEFT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The reads for a block that were handed out as queries
    /// ([`queries`]): each request's number and the block it names.
    /// (`None`: a `read`, which names none: answered with no stamp.)
    static NAMED: RefCell<BTreeMap<u64, Option<u32>>> = RefCell::default();
}

/// From now on the plugin's own read of the tokens the user issues is a
/// test's to answer, on a host that stamps ([`host_stamps`]: otherwise
/// that host answers it by itself: none, as of the block the read names).
pub fn host_leaves_issued() {
    ISSUED_LEFT.with(|s| s.set(true));
}

/// A token's details as the node answers them.
pub fn token_json(id: u32, issuer: &str, name: &str, precision: u8) -> String {
    format!(
        r#"{{"id":{id},"precision":{precision},"flags":0,"issuer":"{issuer}","issued":"0","retired":"0","maxIssued":"100000","icon":null,"name":"{name}"}}"#
    )
}

/// The node answers what the plugin reads of it, one read after the
/// other: each must be the ONE read outstanding, its text must contain
/// the first of the pair, and it must name `floor` as the least its
/// answer may be of. It is answered the second of the pair (the members
/// of the answer's data), stamped with the block of the third.
#[track_caller]
pub fn answered_as_of(asked: &[(&str, &str, u32)], floor: u32) {
    for (text, members, stamp) in asked {
        let outstanding = reads();
        assert_eq!(
            outstanding.len(),
            1,
            "one read of the node, of {text}: {outstanding:?}"
        );
        assert!(outstanding[0].1.contains(text), "{outstanding:?}");
        assert_eq!(
            outstanding[0].2,
            Some(floor),
            "the block the read names: {outstanding:?}"
        );
        reply(outstanding[0].0, OK, stamped(members, *stamp));
    }
}

/// A NODE THAT ANSWERS ONE BLOCK BEHIND THE EVENT IT SENT, for one open
/// live query `page` whose answer is read of the node (the form of
/// `live_apps.rs`'s test of `heldBy`). The tables are at block 40.
///
/// - `first`: the reads the query makes when it is opened, and what the
///   node answers each: all name block 40 (the block the tables are at),
///   and the answer then shows `before`.
/// - `change`: an event of block 42. The reads are made again and name
///   block 42. `behind`: what the node answers them, the LAST from block
///   41 with something that is neither `before` nor `after`: nothing is
///   told the watcher, and nothing more is read.
/// - block 43 goes by: the reads are made again, still for block 42, and
///   answered `then` as of block 42: the watcher is told `after`.
/// - block 44 goes by: nothing is read.
///
/// The faults this catches, of the read under test: asked without the
/// block it is for (a plain query, or a read that names none); an answer
/// stamped below that block held as the read's answer (no read is made
/// with the next update: the watcher stays one change behind) or told the
/// watcher (a figure of before the change); the block asked for rising
/// with the blocks that go by; the read made again by itself, with
/// nothing told the plugin.
#[track_caller]
pub fn one_block_behind(
    subscription: u64,
    page: u64,
    shown: impl Fn(&[u8]) -> serde_json::Value,
    first: &[(&str, &str)],
    before: serde_json::Value,
    change: Event,
    behind: &[(&str, &str, u32)],
    then: &[(&str, &str)],
    after: serde_json::Value,
) {
    let stamped_at = |asked: &[(&str, &str)], block: u32| {
        asked
            .iter()
            .map(|(text, members)| (text.to_string(), members.to_string(), block))
            .collect::<Vec<_>>()
    };
    let give = |asked: Vec<(String, String, u32)>, floor: u32| {
        let asked: Vec<(&str, &str, u32)> = asked
            .iter()
            .map(|(text, members, block)| (text.as_str(), members.as_str(), *block))
            .collect();
        answered_as_of(&asked, floor);
    };
    give(stamped_at(first, 40), 40);
    assert_eq!(shown(&item(page).answer), before, "when it is opened");

    block(subscription, 42, vec![change]);
    assert_eq!(behind.last().map(|(_, _, stamp)| *stamp), Some(41));
    answered_as_of(behind, 42);
    assert_eq!(
        items(page),
        vec![],
        "an answer of before the event's block is not told"
    );
    assert_eq!(reads(), vec![], "no read before the next update");

    block(subscription, 43, vec![]);
    give(stamped_at(then, 42), 42);
    assert_eq!(
        shown(&item(page).answer),
        after,
        "once the node answers as of the event's block"
    );

    block(subscription, 44, vec![]);
    assert_eq!(reads(), vec![], "a read that was taken is not made again");
}

/// From now on the reads that say the block of their answer (`read`,
/// `read_at`) are a test's to answer, each with the stamp the test gives
/// it ([`reads`], with [`stamped`]). Without it this host answers a read
/// for a block AS OF THE BLOCK IT NAMES: such a read is among
/// [`queries`], and what a test replies to it ([`reply`], with
/// [`token_answer`]) is given the plugin stamped with that block; a
/// `read`, which names no block, is among them too and is answered with
/// no stamp.
pub fn host_stamps() {
    STAMPS.with(|s| s.set(true));
}

/// The reads the plugin asked with their block wanted and nobody answered
/// yet: each request's number, its text, and the block it names as the
/// least its answer may be of (`None`: a `read`, which names none).
pub fn reads() -> Vec<(u64, String, Option<u32>)> {
    settle();
    OUT.with(|o| {
        let mut out = o.borrow_mut();
        let (taken, rest): (Vec<Envelope>, Vec<Envelope>) = out
            .drain(..)
            .partition(|e| e.method == "read_at" || e.method == "read");
        *out = rest;
        taken
    })
    .into_iter()
    .map(|e| match e.method.as_str() {
        "read_at" => {
            let asked = psio::from_pssz::<args::read_at>(&e.body).unwrap();
            (
                e.request,
                String::from_utf8(asked.request.body).unwrap(),
                Some(asked.at_least),
            )
        }
        _ => (
            e.request,
            String::from_utf8(psio::from_pssz::<args::read>(&e.body).unwrap().request.body)
                .unwrap(),
            None,
        ),
    })
    .collect()
}

/// The node's answer `{"data":{<members>}}` as the host gives a read it:
/// with the block the node stamped it with.
pub fn stamped(members: &str, block: u32) -> Vec<u8> {
    psio::to_pssz(&psibase_client_plugin::stamp::Stamped {
        body: format!(r#"{{"data":{{{members}}}}}"#).into_bytes(),
        block: Some(psibase_client_plugin::stamp::Stamp {
            number: block,
            id: String::new(),
        }),
    })
}

/// How many times the plugin asked the host to bring something before the user.
pub fn presented() -> u32 {
    PRESENTED.with(std::cell::Cell::get)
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

/// Takes what the plugin sent: a live query's items and ends are filed
/// under their request, the rest is kept for whoever asks (`take`). The
/// plugin's own read of the tokens the user issues is answered here (none).
pub fn settle() {
    broker::tick();
    loop {
        let sent = played::sent_where_every_name_is_registered(plugin);
        if sent.is_empty() {
            return;
        }
        file(sent);
    }
}

fn file(sent: Vec<Envelope>) {
    for e in sent {
        // The host's storage and its presenting, served as a host does.
        if e.to == HOST && e.in_reply_to.is_none() && e.request != 0 {
            match e.method.as_str() {
                "table_get" => {
                    let get = psio::from_pssz::<args::table_get>(&e.body).unwrap();
                    TABLE_GETS.with(|g| *g.borrow_mut().entry(get.table.clone()).or_default() += 1);
                    let row = STORE.with(|s| s.borrow().get(&(get.table, get.key)).cloned());
                    broker::reply(plugin, e.request, OK, psio::to_pssz(&row));
                    continue;
                }
                "table_range" => {
                    let range = psio::from_pssz::<args::table_range>(&e.body).unwrap();
                    let mut rows = Connection::<Vec<u8>>::default();
                    STORE.with(|s| {
                        for (n, (_, value)) in s
                            .borrow()
                            .iter()
                            .filter(|((table, _), _)| *table == range.table)
                            .enumerate()
                        {
                            rows.edges.push(psibase_client_plugin::page::Edge {
                                node: value.clone(),
                                cursor: n.to_string(),
                            });
                        }
                    });
                    broker::reply(plugin, e.request, OK, psio::to_pssz(&rows));
                    continue;
                }
                "table_apply" => {
                    // (Somebody else's write that got there first.)
                    let first = FIRST.with(|f| {
                        let mut f = f.borrow_mut();
                        (!f.is_empty()).then(|| f.remove(0))
                    });
                    if let Some((table, key, value)) = first {
                        STORE.with(|s| s.borrow_mut().insert((table, key), value));
                    }
                    let writes = psio::from_pssz::<args::table_apply>(&e.body)
                        .unwrap()
                        .writes;
                    // As a host: the group is applied only if every row a
                    // write checks is still exactly what it expects.
                    let holds = STORE.with(|s| {
                        let s = s.borrow();
                        writes.iter().all(|write| {
                            !write.check
                                || s.get(&(write.table.clone(), write.key.clone()))
                                    == write.expect.as_ref()
                        })
                    });
                    if !holds {
                        REFUSED.with(|r| r.set(r.get() + 1));
                        broker::reply(plugin, e.request, OK, psio::to_pssz(&false));
                        continue;
                    }
                    for write in writes {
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
                "present" | "dismiss" | "dismiss_to" => {
                    if e.method == "present" {
                        PRESENTED.with(|p| p.set(p.get() + 1));
                    }
                    broker::reply(plugin, e.request, OK, Vec::new());
                    continue;
                }
                _ => {}
            }
        }
        // (On a host that stamps the plugin asks its list of the tokens
        // the user issues for a block: answered none, as of that block.)
        if e.method == "read_at" && !ISSUED_LEFT.with(std::cell::Cell::get) {
            let asked = psio::from_pssz::<args::read_at>(&e.body).unwrap();
            if String::from_utf8_lossy(&asked.request.body).contains("issuedTokens(") {
                broker::reply(
                    plugin,
                    e.request,
                    OK,
                    stamped(
                        r#""issuedTokens":{"edges":[],"pageInfo":{"hasNextPage":false}}"#,
                        asked.at_least,
                    ),
                );
                continue;
            }
        }
        if e.method == "query" && query_text(&e).contains("issuedTokens(") {
            broker::reply(
                plugin,
                e.request,
                OK,
                token_answer(r#""issuedTokens":{"edges":[],"pageInfo":{"hasNextPage":false}}"#),
            );
            continue;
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

/// What the plugin sent with `method`, taken.
fn take(method: &str) -> Vec<Envelope> {
    settle();
    OUT.with(|o| {
        let mut out = o.borrow_mut();
        let (taken, rest) = out.drain(..).partition(|e| e.method == method);
        *out = rest;
        taken
    })
}

fn one(method: &str) -> Envelope {
    let mut found = take(method);
    assert_eq!(found.len(), 1, "one {method}");
    found.remove(0)
}

/// WHAT THE PLUGIN ASKED OF OTHER APPS' PLUGINS with `method` since this
/// was last asked: each request as it went out (to whom, its number, its
/// bytes), taken.
pub fn asked_of_apps(method: &str) -> Vec<Envelope> {
    take(method)
        .into_iter()
        .filter(|e| e.to != HOST && e.in_reply_to.is_none())
        .collect()
}

/// What the host keeps of one of the plugin's kept tables: each row's key
/// and the row, as the plugin wrote them.
pub fn kept_rows(table: &str) -> Vec<(Vec<u8>, Vec<u8>)> {
    STORE.with(|s| {
        s.borrow()
            .iter()
            .filter(|((of, _), _)| of == table)
            .map(|((_, key), row)| (key.clone(), row.clone()))
            .collect()
    })
}

/// ANOTHER PAGE WRITES FIRST: just before the plugin's next group of
/// writes reaches the host, the row of `table` under `key` becomes
/// `row`. Said more than once: one for each coming group, in this order.
pub fn written_first(table: &str, key: Vec<u8>, row: Vec<u8>) {
    FIRST.with(|f| f.borrow_mut().push((table.to_string(), key, row)));
}

/// How many groups of writes the host refused since the test began: a
/// row one of them checked was no longer what the plugin had read.
pub fn refused_writes() -> u32 {
    REFUSED.with(std::cell::Cell::get)
}

/// How many rows of one of its kept tables the plugin asked the host for
/// by key, since the test began.
pub fn table_gets(table: &str) -> u32 {
    settle();
    TABLE_GETS.with(|g| g.borrow().get(table).copied().unwrap_or(0))
}

/// The plugin, signed in as alice: its watch list read (empty) and its one
/// subscription asked. The subscription's number.
pub fn start() -> u64 {
    broker::reset();
    played::reset();
    broker::login(plugin, "alice", "tokens", "c0ffee");
    resubscribed()
}

/// The plugin with NOBODY signed in: a visitor's. It has no subscription
/// to wait for.
pub fn start_signed_out() {
    broker::reset();
    played::reset();
    broker::login(plugin, "", "tokens", "c0ffee");
    settle();
}

/// The host keeps `row` of `table` under `key` from before the plugin was
/// started: what an earlier run of the plugin left with it.
pub fn kept_before(table: &str, key: Vec<u8>, row: Vec<u8>) {
    STORE.with(|s| s.borrow_mut().insert((table.to_string(), key), row));
}

/// The same, signed in as `user` (by the spelling, as a host signs in).
pub fn start_as(user: &str) -> u64 {
    broker::reset();
    played::reset();
    broker::login(plugin, user, "tokens", "c0ffee");
    resubscribed()
}

/// The account `spelling` is registered: the played host's node has its
/// row, and the host answers its number with that spelling.
pub fn register(spelling: &str) {
    played::register(spelling);
}

/// From now on the host FAILS the plugin's `account_names` with these
/// words (`None`: it answers again).
pub fn names_fail(why: Option<&str>) {
    played::names_fail(why);
}

/// How many times the plugin called the host's `account_names`.
pub fn names_asked() -> u32 {
    played::names_asked()
}

/// Every request the played host made of its node about accounts: the
/// numbers each asked.
pub fn names_node_requests() -> Vec<Vec<u64>> {
    played::node_requests()
}

/// The plugin asks for its subscription (again): its watch list from the
/// host's storage (empty), then the subscription. Its number.
pub fn resubscribed() -> u64 {
    one("subscribe").request
}

/// The node answers the wallet's subscription at `block`.
pub fn answer(subscription: u64, block: u32) {
    answer_with(subscription, block, SNAPSHOT);
}

/// The node answers the wallet's subscription at `block` with `snapshot`.
pub fn answer_with(subscription: u64, block: u32, snapshot: &str) {
    let update = host::Update {
        block,
        answer: Some(snapshot.as_bytes().to_vec()),
        events: vec![],
        time: None,
    };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    settle();
}

/// The subscription brings a block with these events.
pub fn block(subscription: u64, block: u32, events: Vec<Event>) {
    let update = host::Update {
        block,
        answer: None,
        events: events.into_iter().map(body).collect(),
        time: None,
    };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    settle();
}

/// The host answers what the plugin asked as `request`. (The answer to
/// a read for a block that was handed out as a query is given with the
/// block it named: see [`host_stamps`].)
pub fn reply(request: u64, method: &str, body: Vec<u8>) {
    let body = match NAMED.with(|n| n.borrow_mut().remove(&request)) {
        Some(block) if method == OK => psio::to_pssz(&psibase_client_plugin::stamp::Stamped {
            body: psio::from_pssz::<Vec<u8>>(&body).expect("an answer's bytes"),
            block: block.map(|number| psibase_client_plugin::stamp::Stamp {
                number,
                id: String::new(),
            }),
        }),
        _ => body,
    };
    broker::reply(plugin, request, method, body);
    settle();
}

/// The queries the plugin asked of the node and nobody answered yet:
/// each request's number and its text. On a host whose stamps are not a
/// test's to give ([`host_stamps`]) the reads for a block are among them.
pub fn queries() -> Vec<(u64, String)> {
    let mut asked: Vec<(u64, String)> = take("query")
        .into_iter()
        .map(|e| (e.request, query_text(&e)))
        .collect();
    if !STAMPS.with(std::cell::Cell::get) {
        for e in take("read_at") {
            let read = psio::from_pssz::<args::read_at>(&e.body).unwrap();
            NAMED.with(|n| n.borrow_mut().insert(e.request, Some(read.at_least)));
            asked.push((e.request, String::from_utf8(read.request.body).unwrap()));
        }
        for e in take("read") {
            let read = psio::from_pssz::<args::read>(&e.body).unwrap();
            NAMED.with(|n| n.borrow_mut().insert(e.request, None));
            asked.push((e.request, String::from_utf8(read.request.body).unwrap()));
        }
        asked.sort();
    }
    asked
}

/// How many keys the list after `field(` in a query names (0: the query
/// has no such field).
fn keys_asked(text: &str, field: &str) -> usize {
    text.split(field)
        .nth(1)
        .and_then(|rest| rest.split(']').next())
        .map_or(0, |list| {
            list.split(',')
                .filter(|key| key.chars().any(|c| c.is_alphanumeric()))
                .count()
        })
}

/// WHAT IS REGISTERED TO BE SHOWN OF TOKENS (the wallet's `display`: an
/// issuer's words of a token, an issuer's mark, a trustee's names of its
/// kinds of account) IS NOTHING: the node answers every such read nobody
/// answered yet, as the service does where nothing is registered (none
/// for each token and each issuer asked, no name of any kind). Every
/// other read is left as it was. The texts of the reads answered, in
/// the order they were asked.
pub fn nothing_registered() -> Vec<String> {
    let mut answered = Vec::new();
    loop {
        settle();
        let asked: Vec<Envelope> = OUT.with(|o| {
            let mut out = o.borrow_mut();
            let (taken, rest) = out.drain(..).partition(|e| {
                e.method == "read"
                    && ["tokensDisplay(", "marks(", "kindNames("]
                        .iter()
                        .any(|field| String::from_utf8_lossy(&e.body).contains(field))
            });
            *out = rest;
            taken
        });
        if asked.is_empty() {
            return answered;
        }
        for e in asked {
            let text =
                String::from_utf8(psio::from_pssz::<args::read>(&e.body).unwrap().request.body)
                    .unwrap();
            let nulls = |count: usize| vec!["null"; count].join(",");
            let mut members = Vec::new();
            if text.contains("tokensDisplay(") {
                members.push(format!(
                    r#""tokensDisplay":[{}]"#,
                    nulls(keys_asked(&text, "tokensDisplay(ids: ["))
                ));
            }
            if text.contains("marks(") {
                members.push(format!(
                    r#""marks":[{}]"#,
                    nulls(keys_asked(&text, "marks(issuers: ["))
                ));
            }
            if text.contains("kindNames(") {
                members.push(r#""kindNames":[]"#.to_string());
            }
            broker::reply(
                plugin,
                e.request,
                OK,
                psio::to_pssz(&psibase_client_plugin::stamp::Stamped {
                    body: format!(r#"{{"data":{{{}}}}}"#, members.join(",")).into_bytes(),
                    block: None,
                }),
            );
            answered.push(text);
        }
    }
}

/// The node's answer to a query: `{"data":{<members>}}`.
pub fn token_answer(members: &str) -> Vec<u8> {
    psio::to_pssz(&format!(r#"{{"data":{{{members}}}}}"#).into_bytes())
}

thread_local! {
    static SEQ: std::cell::Cell<u64> = const { std::cell::Cell::new(7_000_000_000_000_000_000) };
}

/// The number of the next transfer a test makes: each larger than the last.
pub fn next_seq() -> u64 {
    SEQ.with(|s| {
        s.set(s.get() + 1);
        s.get()
    })
}

/// A page of history as the node answers it: these entries (each its
/// number and its memo; bob paid alice 2.5 psi each time), newest first,
/// and whether older ones follow.
pub fn history_answer(entries: &[(u64, &str)], more: bool) -> Vec<u8> {
    token_answer(&history_members(entries, more))
}

/// The same page, as the members of the answer's data.
pub fn history_members(entries: &[(u64, &str)], more: bool) -> String {
    let edges: Vec<String> = entries
        .iter()
        .map(|(seq, memo)| {
            format!(
                r#"{{"cursor":"{seq}","node":{{"seq":"{seq}","transfer":{{"time":"2026-12-18T00:00:00Z","tokenId":1,"from":{{"trustee":"bob","beneficiary":"bob","kind":0,"tag":"0"}},"to":{{"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0"}},"amount":"25000","flags":0,"memo":"{memo}","by":"bob","waited":null}}}}}}"#
            )
        })
        .collect();
    let end = entries.last().map_or(0, |(seq, _)| *seq);
    format!(
        r#""history":{{"edges":[{}],"pageInfo":{{"hasPreviousPage":{more},"endCursor":"{end}"}}}},"headBlock":40"#,
        edges.join(",")
    )
}

/// The wallet's own view calls a method, as request `request`.
pub fn request(request: u64, method: &str, body: Vec<u8>) {
    broker::request(plugin, VIEW, request, method, body);
    settle();
}

/// What a call made with [`request`] was answered, once it was: the
/// answer's bytes, or the failure's words. None: it still waits (for a
/// read of the node, or for the person).
pub fn answer_of(request: u64) -> Option<Result<Vec<u8>, String>> {
    settle();
    if let Some(why) = ENDED.with(|x| x.borrow_mut().remove(&request)) {
        return Some(Err(why));
    }
    OUT.with(|o| {
        let mut out = o.borrow_mut();
        let at = out.iter().position(|e| e.in_reply_to == Some(request))?;
        Some(Ok(out.remove(at).body))
    })
}

/// The one transaction the plugin submitted and nobody answered yet: its request's number.
pub fn submitted() -> u64 {
    one("submit").request
}

/// The host's word that a submitted transaction was applied in `block`.
pub fn applied_in(block: u32) -> Vec<u8> {
    psio::to_pssz(&host::Applied {
        id: "ab".repeat(32),
        block: Some(psibase_client_plugin::stamp::Stamp {
            number: block,
            id: String::new(),
        }),
    })
}

/// A call of `method` by `from`, on a chain of messages `origin` began:
/// the answer's bytes, or the failure's words.
pub fn call_as(
    request: u64,
    from: &str,
    origin: &str,
    method: &str,
    body: Vec<u8>,
) -> Result<Vec<u8>, String> {
    ENDED.with(|x| x.borrow_mut().remove(&request));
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
    if let Some(why) = ENDED.with(|x| x.borrow_mut().remove(&request)) {
        return Err(why);
    }
    OUT.with(|o| {
        let mut out = o.borrow_mut();
        let at = out
            .iter()
            .position(|e| e.in_reply_to == Some(request))
            .expect("an answer");
        Ok(out.remove(at).body)
    })
}

/// alice lets `app` read her balances: the app asks, and she says yes in
/// the wallet's own view.
pub fn grant_reads(app: &str) {
    let asked = call_as(801, app, app, "request_read", psio::to_pssz(&()))
        .expect_err("the user has to decide");
    let id = asked
        .split(':')
        .nth(1)
        .unwrap()
        .trim()
        .strip_prefix("tokens ")
        .unwrap()
        .to_string();
    call_as(802, VIEW, "tokens", "decide", psio::to_pssz(&(id, true))).expect("decided");
}

/// The wallet's own view opens a live query, numbered `request`.
pub fn open(request: u64, query: Vec<u8>) -> u64 {
    open_as(request, VIEW, "tokens", query)
}

/// A live query opened by `from`, on a chain of messages `origin` began.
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

/// The items the live query was answered with since last asked.
pub fn items(request: u64) -> Vec<Live> {
    settle();
    ITEMS.with(|i| i.borrow_mut().remove(&request).unwrap_or_default())
}

/// The one item that came since last asked.
pub fn item(request: u64) -> Live {
    let mut items = items(request);
    assert_eq!(items.len(), 1, "one answer: {items:?}");
    items.remove(0)
}

/// The last of the items that came since last asked.
pub fn last(request: u64) -> Live {
    items(request).pop().expect("an answer")
}

/// Why the live query ended, if it has.
pub fn ended(request: u64) -> Option<String> {
    settle();
    ENDED.with(|x| x.borrow().get(&request).cloned())
}

/// The asker lets go of the live query.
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
        let schema =
            psio::graphql::GqlSchema::from_bytes(tokens_client_plugin::api::live_schema::SCHEMA)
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
