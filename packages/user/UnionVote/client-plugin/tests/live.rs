//! LIVE QUERIES of Union Vote's plugin against a played host: what an open
//! query is answered from what the plugin holds, what the plugin reads and
//! when, what is kept current (a union's members, by the service's
//! member-change event) and what is not (a motion), and that nothing here
//! pauses. No node and no broker.
//!
//! The chain played here answers as `packages/user/UnionVote/query-service`
//! does: every account as the text of its NUMBER, or (`Chain::names`) by
//! its name, as the browser's host words the same answer. The values a
//! test expects are written by hand in the test.
//!
//! Each test runs for an account whose name is its number's text and for
//! one whose name is hashed. Each names the fault it is there to catch.

use event_wire::Audience;
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::Update;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use union_vote_client_plugin::__dispatcher as plugin;
use union_vote_client_plugin::MembersChangedData;

const VIEW: &str = "union-vote/view";
/// A name that is hashed, one that reads back, and another hashed one.
const HASHED: &str = "tkbznonku";
const READABLE: &str = "tkaghnhqw";
const OTHER: &str = "mhcfhrdpw";
/// The accounts a test is run as: readable, then hashed.
const READERS: [&str; 2] = [READABLE, HASHED];

fn number(text: &str) -> u64 {
    let number = psibase_names::account_number_from_str(text);
    assert_ne!(number, 0, "{text}");
    number
}

/// The text of an account's number.
fn written(name: &str) -> String {
    psibase_names::account_number_to_string(number(name))
}

#[test]
fn the_names_are_what_the_tests_take_them_for() {
    assert_eq!(written(READABLE), READABLE);
    assert_eq!(written(HASHED), "#lahl5g6q6hxia");
    assert!(written(OTHER).starts_with('#'));
    assert_ne!(written(OTHER), written(HASHED));
}

#[derive(Clone)]
struct Kept {
    account: &'static str,
    members: Vec<(&'static str, u32)>,
    governed: bool,
    changes: u32,
}

#[derive(Clone)]
struct MotionKept {
    id: u64,
    union: &'static str,
    proposer: &'static str,
    title: &'static str,
    votes: Vec<(&'static str, bool)>,
    /// `open`, `executed`, `expired`, `withdrawn`.
    state: &'static str,
    /// Listed by `motionsOf` (the service keeps every open one and the last that ended).
    listed: bool,
}

struct World {
    unions: Vec<Kept>,
    motions: Vec<MotionKept>,
    /// Accounts are worded by their names (the browser's host); false: by the text of their numbers.
    names: bool,
    block: u32,
    /// Every read fails, with these words.
    fail: Option<&'static str>,
    /// The host has no stamped read (`read`, `read_at`): only the plain `query`.
    plain: bool,
    /// The service answers what was not asked: `union` (another union), `stray` (a motion of another union
    /// among a union's), `motion` (another motion).
    lie: Option<&'static str>,
    /// Reads are not answered until `release`: the requests that wait, with their queries.
    hold: bool,
    waiting: Vec<(u64, String)>,
    /// The reads the plugin had the host make: the query, and the block it was to be of or later.
    reads: Vec<(String, Option<u32>)>,
    /// The subscriptions the plugin made: the request and the query.
    subscriptions: Vec<(u64, String)>,
    /// The subscriptions the plugin let go of.
    let_go: Vec<u64>,
    /// What the plugin told its views: the method and the body.
    told: Vec<(String, Vec<u8>)>,
    replies: BTreeMap<u64, Envelope>,
    items: BTreeMap<u64, Vec<Live>>,
    next: u64,
}

/// The value of the argument `name` in a query's text.
fn argument(query: &str, name: &str) -> String {
    let from = query
        .find(&format!("{name}: \""))
        .unwrap_or_else(|| panic!("{query}: no {name}"))
        + name.len()
        + 3;
    query[from..from + query[from..].find('"').unwrap()].to_string()
}

impl World {
    /// tradeunion (READABLE 12, HASHED 16, OTHER 20) with motion 2, open, on which OTHER said yes; and
    /// guild (OTHER 5 only) with motion 7. Motion 1 of tradeunion ended long ago and is no longer listed.
    fn start(user: &str) -> World {
        broker::reset();
        // (A thread of these tests plays several worlds on the one plugin: nobody is signed in between two,
        // which drops what the plugin held of the world before.)
        broker::login(plugin, "", "union-vote", &"07".repeat(32));
        broker::login(plugin, user, "union-vote", &"07".repeat(32));
        let mut world = World {
            unions: vec![
                Kept {
                    account: "tradeunion",
                    members: vec![(READABLE, 12), (HASHED, 16), (OTHER, 20)],
                    governed: true,
                    changes: 1,
                },
                Kept {
                    account: "guild",
                    members: vec![(OTHER, 5)],
                    governed: true,
                    changes: 1,
                },
            ],
            motions: vec![
                MotionKept {
                    id: 1,
                    union: "tradeunion",
                    proposer: OTHER,
                    title: "Hire a hall",
                    votes: vec![(OTHER, true), (HASHED, true)],
                    state: "executed",
                    listed: false,
                },
                MotionKept {
                    id: 2,
                    union: "tradeunion",
                    proposer: OTHER,
                    title: "Pay 500 to printer",
                    votes: vec![(OTHER, true)],
                    state: "open",
                    listed: true,
                },
                MotionKept {
                    id: 7,
                    union: "guild",
                    proposer: OTHER,
                    title: "Buy a banner",
                    votes: vec![],
                    state: "open",
                    listed: true,
                },
            ],
            names: false,
            block: 40,
            fail: None,
            plain: false,
            lie: None,
            hold: false,
            waiting: Vec::new(),
            reads: Vec::new(),
            subscriptions: Vec::new(),
            let_go: Vec::new(),
            told: Vec::new(),
            replies: BTreeMap::new(),
            items: BTreeMap::new(),
            next: 100,
        };
        world.serve();
        world
    }

    fn worded(&self, name: &str) -> String {
        match self.names {
            true => name.to_string(),
            false => written(name),
        }
    }

    fn union_view(&self, union: &Kept) -> Value {
        let total: u64 = union.members.iter().map(|(_, votes)| *votes as u64).sum();
        json!({
            "account": self.worded(union.account), "totalVotes": total.to_string(),
            "needed": (total / 2 + 1).to_string(), "period": 259200, "governed": union.governed,
            "changes": union.changes, "changed": "2026-12-01T10:00:00Z",
            "members": union.members.iter()
                .map(|(member, votes)| json!({ "account": self.worded(member), "votes": votes }))
                .collect::<Vec<_>>()
        })
    }

    fn motion_view(&self, motion: &MotionKept) -> Value {
        let union = self
            .unions
            .iter()
            .find(|u| u.account == motion.union)
            .unwrap();
        let total: u64 = union.members.iter().map(|(_, votes)| *votes as u64).sum();
        let held = |who: &str| {
            union
                .members
                .iter()
                .find(|(m, _)| *m == who)
                .map_or(0, |(_, v)| *v)
        };
        let said = |yes: bool| -> u64 {
            motion
                .votes
                .iter()
                .filter(|(_, vote)| *vote == yes)
                .map(|(who, _)| held(who) as u64)
                .sum()
        };
        let open = motion.state == "open";
        json!({
            "id": motion.id.to_string(), "account": self.worded(motion.union),
            "proposer": self.worded(motion.proposer), "title": motion.title,
            "opened": "2026-12-14T09:48:00Z", "closes": "2026-12-17T09:48:00Z",
            "yes": said(true).to_string(), "no": said(false).to_string(), "total": total.to_string(),
            "needed": (total / 2 + 1).to_string(), "passed": said(true) > total / 2,
            "cannotPass": false, "executed": motion.state == "executed", "closed": !open,
            "state": motion.state, "ended": if open { Value::Null } else { json!("2026-12-15T08:00:00Z") },
            "secondsLeft": if open { 1000 } else { 0 },
            "votes": motion.votes.iter()
                .map(|(member, yes)| json!({ "member": self.worded(member), "yes": yes,
                    "votes": held(member), "when": "2026-12-14T10:00:00Z" }))
                .collect::<Vec<_>>(),
            "notVoted": union.members.iter()
                .filter(|(member, _)| !motion.votes.iter().any(|(who, _)| who == member))
                .map(|(member, votes)| json!({ "account": self.worded(member), "votes": votes }))
                .collect::<Vec<_>>(),
            "actions": [{ "sender": self.worded(motion.union), "service": "tokens",
                "method": "credit", "rawData": "0a0b0c" }]
        })
    }

    /// The answer to one of the plugin's queries, as the query service gives it.
    fn answer(&self, query: &str) -> String {
        let data = if query.contains(" unionsOf(member:") {
            let member = number(&argument(query, "member"));
            json!({ "unionsOf": self.unions.iter()
                .filter(|u| u.governed && u.members.iter().any(|(m, _)| number(m) == member))
                .map(|u| json!({ "account": self.worded(u.account) }))
                .collect::<Vec<_>>() })
        } else if query.contains(" union(account:") {
            let asked = number(&argument(query, "account"));
            match self.unions.iter().find(|u| number(u.account) == asked) {
                Some(union) => json!({
                    "union": self.union_view(match self.lie {
                        Some("union") => self.unions.iter().find(|u| u.account != union.account).unwrap(),
                        _ => union,
                    }),
                    "motionsOf": self.motions.iter().rev()
                        .filter(|m| m.listed && (m.union == union.account || self.lie == Some("stray")))
                        .map(|m| self.motion_view(m)).collect::<Vec<_>>()
                }),
                None => json!({ "union": null, "motionsOf": [] }),
            }
        } else if query.contains(" motion(id:") {
            let id: u64 = argument(query, "id").parse().unwrap();
            let id = if self.lie == Some("motion") { 2 } else { id };
            json!({ "motion": self.motions.iter().find(|m| m.id == id).map(|m| self.motion_view(m)) })
        } else {
            panic!("the plugin asked the chain {query}");
        };
        json!({ "data": data }).to_string()
    }

    /// Answers what the plugin asks of the host until nothing more comes.
    /// A PAUSE IS NEVER ASKED FOR: `sleep` fails the test.
    fn serve(&mut self) {
        for _ in 0..10_000 {
            let out = broker::sent();
            if out.is_empty() {
                return;
            }
            for envelope in out {
                if let Some(request) = envelope.in_reply_to {
                    if envelope.method == NEXT {
                        self.items
                            .entry(request)
                            .or_default()
                            .push(psio::from_pssz(&envelope.body).unwrap());
                    } else {
                        self.replies.insert(request, envelope);
                    }
                    continue;
                }
                if envelope.to != HOST {
                    // (What the plugin tells its views.)
                    self.told
                        .push((envelope.method.clone(), envelope.body.clone()));
                    continue;
                }
                let id = envelope.request;
                match envelope.method.as_str() {
                    method @ ("read" | "read_at") => {
                        let (query, at_least) = if method == "read" {
                            let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                            (String::from_utf8(a.request.body).unwrap(), None)
                        } else {
                            let a: args::read_at = psio::from_pssz(&envelope.body).unwrap();
                            (String::from_utf8(a.request.body).unwrap(), Some(a.at_least))
                        };
                        if self.plain {
                            let words = format!("no such method: {method}");
                            broker::reply(plugin, id, ERROR, psio::to_pssz(&words));
                            continue;
                        }
                        self.reads.push((query.clone(), at_least));
                        if self.hold {
                            self.waiting.push((id, query));
                            continue;
                        }
                        if let Some(words) = self.fail {
                            broker::reply(plugin, id, ERROR, psio::to_pssz(&words.to_string()));
                            continue;
                        }
                        let read = Stamped {
                            body: self.answer(&query).into_bytes(),
                            block: Some(Stamp {
                                number: self.block,
                                id: "ab".repeat(32),
                            }),
                        };
                        broker::reply(plugin, id, OK, psio::to_pssz(&read));
                    }
                    "query" if self.plain => {
                        let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body).unwrap();
                        self.reads.push((query.clone(), None));
                        let body = self.answer(&query).into_bytes();
                        broker::reply(plugin, id, OK, psio::to_pssz(&body));
                    }
                    CANCEL => self.let_go.push(psio::from_pssz(&envelope.body).unwrap()),
                    "subscribe" => {
                        let a: args::subscribe = psio::from_pssz(&envelope.body).unwrap();
                        self.subscriptions
                            .push((id, String::from_utf8(a.request.body).unwrap()));
                    }
                    other => panic!("the plugin asked the host for {other}"),
                }
            }
        }
        panic!("the plugin never came to rest");
    }

    /// The reads that waited are answered, as the chain is now.
    fn release(&mut self) {
        self.hold = false;
        for (id, query) in std::mem::take(&mut self.waiting) {
            let read = Stamped {
                body: self.answer(&query).into_bytes(),
                block: Some(Stamp {
                    number: self.block,
                    id: "ab".repeat(32),
                }),
            };
            broker::reply(plugin, id, OK, psio::to_pssz(&read));
        }
        self.serve();
    }

    /// The node's next message on the plugin's newest subscription.
    fn update(&mut self, events: Vec<Vec<u8>>) {
        let request = self.subscriptions.last().expect("a subscription").0;
        let update = Update {
            block: self.block,
            answer: None,
            events,
        };
        broker::reply(plugin, request, NEXT, psio::to_pssz(&update));
        self.serve();
    }

    /// The node answers the subscription: the service's events come from now on.
    fn follow(&mut self) {
        self.update(vec![]);
    }

    fn send(&mut self, method: &str, body: Vec<u8>) -> u64 {
        self.next += 1;
        let request = self.next;
        broker::request(plugin, VIEW, request, method, body);
        self.serve();
        request
    }

    /// The view opens a live query: its number.
    fn open(&mut self, query: &Prepared) -> u64 {
        self.send("live", psio::to_pssz(&(query.request(),)))
    }

    /// The items the live query was answered with since last asked.
    fn items(&mut self, request: u64) -> Vec<Live> {
        self.serve();
        self.items.remove(&request).unwrap_or_default()
    }

    /// The newest item that came since last asked.
    fn item(&mut self, request: u64) -> Live {
        self.items(request).pop().expect("an answer")
    }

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
        self.serve();
    }

    /// The view says to read again; the failure's words if it failed.
    fn check(&mut self) -> Result<(), String> {
        let request = self.send("check", psio::to_pssz(&()));
        let reply = self.replies.remove(&request).expect("an answer");
        match reply.method == OK {
            true => Ok(()),
            false => Err(psio::from_pssz::<String>(&reply.body).unwrap()),
        }
    }

    /// The queries read since last asked, each said by its first field and argument.
    fn read(&mut self) -> Vec<String> {
        std::mem::take(&mut self.reads)
            .into_iter()
            .map(|(query, at_least)| {
                let what = if query.contains(" unionsOf(") {
                    format!("unionsOf {}", argument(&query, "member"))
                } else if query.contains(" union(") {
                    format!("union {}", argument(&query, "account"))
                } else {
                    format!("motion {}", argument(&query, "id"))
                };
                match at_least {
                    Some(block) => format!("{what} at {block}"),
                    None => what,
                }
            })
            .collect()
    }

    fn union_mut(&mut self, account: &str) -> &mut Kept {
        self.unions
            .iter_mut()
            .find(|u| u.account == account)
            .unwrap()
    }

    /// The service's member-change event for `account`, on the plugin's newest subscription.
    fn members_changed(&mut self, account: &str) {
        self.block += 1;
        self.update(vec![members_event(account)]);
    }
}

/// The service's member-change event for `account`, as a subscriber is sent it.
fn members_event(account: &str) -> Vec<u8> {
    let data = psio::to_pssz(&MembersChangedData {
        account: number(account),
    });
    let packed = event_wire::pack(&Audience::Accounts(vec![number(account)]), 6, &data);
    let (_, body) = event_wire::unpack(&packed).unwrap();
    let mut body = body.to_vec();
    body[2..10].copy_from_slice(&number("union-vote").to_le_bytes());
    body
}

/// A query prepared against the schema the plugin publishes, as a view has
/// it when it is built; here, with the compiler at hand.
struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    fn new(text: &str) -> Prepared {
        let schema =
            psio::graphql::GqlSchema::from_bytes(union_vote_client_plugin::api::live::SCHEMA)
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

    fn request(&self) -> Vec<u8> {
        self.request_with("{}")
    }

    /// The request with the query's variables given, as JSON.
    fn request_with(&self, variables: &str) -> Vec<u8> {
        let values = psio::graphql::variables_from_json(variables).unwrap();
        self.query.request(&self.schema, &values, None).unwrap()
    }

    fn read(&self, answer: &[u8]) -> Value {
        serde_json::from_str(
            &self
                .query
                .response_json(&self.schema, None, answer)
                .unwrap(),
        )
        .unwrap()
    }

    fn field(&self, answer: &[u8], name: &str) -> Value {
        self.read(answer)["data"][name].clone()
    }

    fn failure(&self, answer: &[u8]) -> Option<String> {
        self.read(answer)["errors"][0]["message"]
            .as_str()
            .map(str::to_string)
    }
}

const MEMBER: &str = "account number votes you";
const MOTION: &str = "id union unionNumber proposer title opened closes yes no total needed passed cannotPass executed closed state ended secondsLeft voted youMoved votes { member number yes votes when } notVoted { account number votes you } actions { sender service method rawData }";

fn unions_query() -> Prepared {
    Prepared::new(&format!(
        "{{ unions {{ account number totalVotes needed period governed changes changed yours members {{ {MEMBER} }} }} }}"
    ))
}
fn union_query(account: &str) -> Prepared {
    Prepared::new(&format!(
        "{{ union(account: \"{account}\") {{ account number totalVotes needed yours members {{ {MEMBER} }} }} }}"
    ))
}
fn motions_query(union: &str) -> Prepared {
    Prepared::new(&format!("{{ motions(union: \"{union}\") {{ {MOTION} }} }}"))
}
fn motion_query(id: &str) -> Prepared {
    Prepared::new(&format!("{{ motion(id: \"{id}\") {{ {MOTION} }} }}"))
}
fn awaiting_query() -> Prepared {
    Prepared::new("{ awaiting { id union title voted } }")
}

/// The votes `who` holds in tradeunion, by hand.
fn held(who: &str) -> u64 {
    match who {
        READABLE => 12,
        HASHED => 16,
        _ => 20,
    }
}

// FAULT: the unions are not the reader's; a member is not told which it is
// or what it holds (compared by text: a hashed reader is nobody); a second
// query reads again what is held.
#[test]
fn the_readers_unions_are_read_once_and_say_which_member_the_reader_is() {
    for reader in READERS {
        for names in [false, true] {
            let mut world = World::start(reader);
            world.names = names;
            let query = unions_query();
            let open = world.open(&query);
            let item = world.item(open);
            assert_eq!(item.block, 40, "{reader}");
            let unions = query.field(&item.answer, "unions");
            assert_eq!(unions.as_array().map(Vec::len), Some(1), "{reader}");
            let union = &unions[0];
            let said = |name: &str| {
                if names {
                    name.to_string()
                } else {
                    written(name)
                }
            };
            assert_eq!(union["account"], "tradeunion");
            assert_eq!(union["number"], "tradeunion");
            assert_eq!(
                (&union["totalVotes"], &union["needed"], &union["period"]),
                (&json!(48), &json!(25), &json!(259200)),
                "{reader}"
            );
            assert_eq!(
                (&union["governed"], &union["changes"], &union["changed"]),
                (&json!(true), &json!(1), &json!("2026-12-01T10:00:00Z"))
            );
            assert_eq!(union["yours"], json!(held(reader)), "{reader}");
            let members = union["members"].as_array().unwrap();
            let expected: Vec<Value> = [(READABLE, 12), (HASHED, 16), (OTHER, 20)]
                .iter()
                .map(|(name, votes)| {
                    json!({ "account": said(name), "number": written(name), "votes": votes,
                        "you": name == &reader })
                })
                .collect();
            assert_eq!(members, &expected, "{reader} names {names}");
            // READ ONCE: the list, then the one union with its motions. The reader is asked about as the host
            // says it.
            assert_eq!(
                world.read(),
                [format!("unionsOf {reader}"), "union tradeunion".to_string()],
                "{reader}"
            );
            // TWO QUERIES OPENED AT ONCE that select the same things: each thing is read once, and both
            // are answered.
            let mut twice = World::start(reader);
            twice.names = names;
            for request in [901, 902] {
                broker::request(
                    plugin,
                    VIEW,
                    request,
                    "live",
                    psio::to_pssz(&(query.request(),)),
                );
            }
            twice.serve();
            assert_eq!(
                twice.read(),
                [format!("unionsOf {reader}"), "union tradeunion".to_string()],
                "{reader}"
            );
            let (one, two) = (twice.item(901), twice.item(902));
            assert_eq!(
                (&one.answer, &two.answer),
                (&item.answer, &item.answer),
                "{reader}"
            );
            // (That world is put away: the first one's is read again below.)
            let mut world = World::start(reader);
            world.names = names;
            let open = world.open(&query);
            let item = world.item(open);
            world.read();
            // A second query of what is held reads nothing, and is answered the same.
            let again = world.open(&query);
            assert_eq!(world.item(again).answer, item.answer, "{reader}");
            let one = union_query("tradeunion");
            let third = world.open(&one);
            assert_eq!(
                query.field(&item.answer, "unions")[0]["members"],
                one.field(&world.item(third).answer, "union")["members"]
            );
            assert_eq!(world.read(), Vec::<String>::new(), "{reader}");
        }
    }
}

// FAULT: a union is held by the text it was asked for by (two reads, two
// rows); a union is looked for by going through what is held and comparing
// texts.
#[test]
fn a_union_is_held_by_its_number_whichever_text_it_is_asked_by() {
    for reader in READERS {
        let mut world = World::start(reader);
        world.names = true;
        // A union whose own name is hashed.
        world.unions.push(Kept {
            account: HASHED,
            members: vec![(reader, 3), ("bob", 4)],
            governed: true,
            changes: 2,
        });
        let by_name = union_query(HASHED);
        let open = world.open(&by_name);
        let first = by_name.field(&world.item(open).answer, "union");
        assert_eq!(first["number"], "#lahl5g6q6hxia", "{reader}");
        assert_eq!(first["account"], HASHED, "{reader}");
        assert_eq!(
            (&first["totalVotes"], &first["yours"]),
            (&json!(7), &json!(3))
        );
        assert_eq!(world.read(), ["union #lahl5g6q6hxia"], "{reader}");
        // Under the text of its number: the same union, and nothing is read.
        let by_number = union_query("#lahl5g6q6hxia");
        let open = world.open(&by_number);
        assert_eq!(by_number.field(&world.item(open).answer, "union"), first);
        assert_eq!(world.read(), Vec::<String>::new(), "{reader}");
        // An account with no union: null, read once.
        let none = union_query("nobody");
        let open = world.open(&none);
        let item = world.item(open);
        assert_eq!(none.field(&item.answer, "union"), Value::Null);
        assert_eq!(none.failure(&item.answer), None);
        let open = world.open(&none);
        assert_eq!(none.field(&world.item(open).answer, "union"), Value::Null);
        assert_eq!(world.read(), ["union nobody"], "{reader}");
        // What is no account's text is the field's failure, and nothing is asked.
        let bad = union_query("No Such");
        let open = world.open(&bad);
        let item = world.item(open);
        assert_eq!(
            bad.failure(&item.answer).as_deref(),
            Some("\"No Such\" is not an account")
        );
        assert_eq!(world.read(), Vec::<String>::new());
    }
}

// FAULT: a motion's tally, its voters or its actions are not what the
// chain said; whose a vote is and who moved it are compared by text (a
// hashed reader is told it has not voted); a motion read with its union
// is read again when asked for by its id.
#[test]
fn a_motion_says_what_was_read_and_what_the_reader_did_in_it() {
    for reader in READERS {
        let mut world = World::start(reader);
        // The reader moved motion 2 and said no on it; OTHER said yes.
        world.motions[1].proposer = reader;
        world.motions[1].votes = vec![(OTHER, true), (reader, false)];
        let query = motions_query("tradeunion");
        let open = world.open(&query);
        let item = world.item(open);
        let motions = query.field(&item.answer, "motions");
        assert_eq!(motions.as_array().map(Vec::len), Some(1), "{reader}");
        let m = &motions[0];
        assert_eq!(
            (&m["id"], &m["union"], &m["unionNumber"], &m["title"]),
            (
                &json!("2"),
                &json!("tradeunion"),
                &json!("tradeunion"),
                &json!("Pay 500 to printer")
            )
        );
        assert_eq!(m["proposer"], json!(written(reader)));
        assert_eq!(
            (&m["yes"], &m["no"], &m["total"], &m["needed"]),
            (&json!(20), &json!(held(reader)), &json!(48), &json!(25)),
            "{reader}"
        );
        assert_eq!(
            (
                &m["passed"],
                &m["cannotPass"],
                &m["executed"],
                &m["closed"],
                &m["state"]
            ),
            (
                &json!(false),
                &json!(false),
                &json!(false),
                &json!(false),
                &json!("open")
            )
        );
        assert_eq!(
            (&m["opened"], &m["closes"], &m["ended"], &m["secondsLeft"]),
            (
                &json!("2026-12-14T09:48:00Z"),
                &json!("2026-12-17T09:48:00Z"),
                &json!(""),
                &json!(1000)
            )
        );
        assert_eq!(
            (&m["voted"], &m["youMoved"]),
            (&json!("no"), &json!(true)),
            "{reader}"
        );
        assert_eq!(
            m["votes"],
            json!([
                { "member": written(OTHER), "number": written(OTHER), "yes": true, "votes": 20, "when": "2026-12-14T10:00:00Z" },
                { "member": written(reader), "number": written(reader), "yes": false, "votes": held(reader), "when": "2026-12-14T10:00:00Z" }
            ]),
            "{reader}"
        );
        let third = if reader == READABLE { HASHED } else { READABLE };
        assert_eq!(
            m["notVoted"],
            json!([{ "account": written(third), "number": written(third), "votes": held(third), "you": false }])
        );
        // The packed arguments are bytes (said here as the list of them), not hex text.
        assert_eq!(
            m["actions"],
            json!([{ "sender": "tradeunion", "service": "tokens", "method": "credit", "rawData": [10, 11, 12] }])
        );
        assert_eq!(world.read(), ["union tradeunion"], "{reader}");
        // BY ITS ID: the same motion, with no read.
        let one = motion_query("2");
        let open = world.open(&one);
        assert_eq!(
            &one.field(&world.item(open).answer, "motion"),
            m,
            "{reader}"
        );
        assert_eq!(world.read(), Vec::<String>::new(), "{reader}");
        // A motion the union no longer lists: read by its id, once. The reader did nothing in it.
        let old = motion_query("1");
        let open = world.open(&old);
        let said = old.field(&world.item(open).answer, "motion");
        assert_eq!(
            (
                &said["title"],
                &said["state"],
                &said["executed"],
                &said["closed"],
                &said["ended"]
            ),
            (
                &json!("Hire a hall"),
                &json!("executed"),
                &json!(true),
                &json!(true),
                &json!("2026-12-15T08:00:00Z")
            )
        );
        assert_eq!(
            (&said["voted"], &said["youMoved"]),
            (
                &json!(if reader == HASHED { "yes" } else { "" }),
                &json!(false)
            ),
            "{reader}"
        );
        let open = world.open(&old);
        world.item(open);
        assert_eq!(world.read(), ["motion 1"], "{reader}");
        // No such motion: null; what is no number: the field's failure.
        let none = motion_query("99");
        let open = world.open(&none);
        assert_eq!(none.field(&world.item(open).answer, "motion"), Value::Null);
        let bad = motion_query("two");
        let open = world.open(&bad);
        assert_eq!(
            bad.failure(&world.item(open).answer).as_deref(),
            Some("\"two\" is not a motion's number")
        );
        assert_eq!(world.read(), ["motion 99"], "{reader}");
    }
}

// FAULT: a motion the reader voted on, one that ended, or one of a union
// the reader is not in waits for its vote; the newest is not first.
#[test]
fn what_waits_for_the_readers_vote_is_said_from_what_is_held() {
    for reader in READERS {
        let mut world = World::start(reader);
        // Another open motion of tradeunion that the reader voted on, a newer one it has not, and one that expired.
        for (id, votes, state) in [
            (3, vec![(reader, true)], "open"),
            (5, vec![(OTHER, false)], "open"),
            (4, vec![], "expired"),
        ] {
            world.motions.push(MotionKept {
                id,
                union: "tradeunion",
                proposer: OTHER,
                title: "Another",
                votes,
                state,
                listed: true,
            });
        }
        let query = awaiting_query();
        let open = world.open(&query);
        let item = world.item(open);
        // 5 and 2 of tradeunion; not 3 (voted), not 4 (expired), not 7 (guild: not the reader's).
        assert_eq!(
            query.field(&item.answer, "awaiting"),
            json!([
                { "id": "5", "union": "tradeunion", "title": "Another", "voted": "" },
                { "id": "2", "union": "tradeunion", "title": "Pay 500 to printer", "voted": "" }
            ]),
            "{reader}"
        );
        assert_eq!(
            world.read(),
            [format!("unionsOf {reader}"), "union tradeunion".to_string()]
        );
    }
}

// FAULT: a union the reader is told nothing of, or a motion of one, says
// it is kept current; a union of the reader's, or its motions, do not say
// so once the node sends the service's events, or say so before.
#[test]
fn an_answer_says_whether_it_is_kept_current() {
    for reader in READERS {
        let mut world = World::start(reader);
        let (mine, motions, others) = (
            union_query("tradeunion"),
            motions_query("tradeunion"),
            union_query("guild"),
        );
        let (a, b, c) = (world.open(&mine), world.open(&motions), world.open(&others));
        // The node has not answered the subscription: nothing is followed.
        assert_eq!(
            (
                world.item(a).followed,
                world.item(b).followed,
                world.item(c).followed
            ),
            (false, false, false),
            "{reader}"
        );
        assert_eq!(world.subscriptions.len(), 1, "{reader}");
        assert!(world.subscriptions[0]
            .1
            .contains(&format!("unionsOf(member: \"{reader}\")")));
        // IT ANSWERS: the reader's own union and its motions are kept current, and say so, with no read.
        // The union the reader is no member of says nothing new: it is as of its read.
        world.read();
        world.follow();
        assert!(world.item(a).followed, "{reader}");
        assert!(world.item(b).followed, "{reader}");
        assert_eq!(world.items(c).len(), 0, "{reader}");
        assert_eq!(world.read(), Vec::<String>::new(), "{reader}");
        let (b, c) = (world.open(&motions), world.open(&others));
        assert_eq!(
            (world.item(b).followed, world.item(c).followed),
            (true, false),
            "{reader}"
        );
        // The reader's unions as a list are kept current; so is what waits for its vote in them.
        let (list, waiting) = (unions_query(), awaiting_query());
        let (d, e) = (world.open(&list), world.open(&waiting));
        assert_eq!(
            (world.item(d).followed, world.item(e).followed),
            (true, true),
            "{reader}"
        );
        // One motion by its id: of the reader's union, kept current; of a union the reader is no member
        // of (held, as `others` read it), as of its read; and so the motions of that union.
        let (one, theirs, their_list) =
            (motion_query("2"), motion_query("7"), motions_query("guild"));
        let (g, h, i) = (
            world.open(&one),
            world.open(&theirs),
            world.open(&their_list),
        );
        assert_eq!(
            (
                world.item(g).followed,
                world.item(h).followed,
                world.item(i).followed
            ),
            (true, false, false),
            "{reader}"
        );
        // A UNION THAT IS THE READER ITSELF is told its own changes.
        world.unions.push(Kept {
            account: reader,
            members: vec![(OTHER, 1)],
            governed: true,
            changes: 1,
        });
        let own = union_query(reader);
        let f = world.open(&own);
        assert!(world.item(f).followed, "{reader}");
    }
}

// FAULT: a member change of a union that is held is not seen until
// something is pressed; it is read as of an older block; a union nobody
// asked about is read; the views are no longer told.
#[test]
fn a_member_change_of_a_union_that_is_held_is_read_and_said_with_nothing_pressed() {
    for reader in READERS {
        let mut world = World::start(reader);
        let query = union_query("tradeunion");
        let open = world.open(&query);
        world.follow();
        world.items(open);
        world.read();
        // The votes change on the chain. Nothing says so yet: nothing is read, nothing is answered.
        world.union_mut("tradeunion").members = vec![(READABLE, 1), (HASHED, 2), ("bob", 30)];
        assert_eq!(world.items(open).len(), 0);
        assert_eq!(world.read(), Vec::<String>::new());
        // THE EVENT: that union is read, as of the event's block or later, and the open query is answered.
        world.members_changed("tradeunion");
        assert_eq!(world.read(), ["union tradeunion at 41"], "{reader}");
        let item = world.item(open);
        assert_eq!((item.block, item.followed), (41, true), "{reader}");
        let union = query.field(&item.answer, "union");
        assert_eq!(
            (&union["totalVotes"], &union["needed"], &union["yours"]),
            (
                &json!(33),
                &json!(17),
                &json!(if reader == READABLE { 1 } else { 2 })
            ),
            "{reader}"
        );
        assert_eq!(union["members"][2]["account"], "bob");
        // The views are told, as they always were.
        let told: Vec<&str> = world
            .told
            .iter()
            .map(|(method, _)| method.as_str())
            .collect();
        assert_eq!(told, ["roles_members_changed"], "{reader}");
        assert_eq!(
            psio::from_pssz::<(String,)>(&world.told[0].1).unwrap().0,
            "tradeunion"
        );
        // A UNION NOBODY ASKED ABOUT: told, and not read.
        world.members_changed("guild");
        assert_eq!(world.read(), Vec::<String>::new(), "{reader}");
        assert_eq!(world.told.len(), 2);
        assert_eq!(world.items(open).len(), 0);
    }
}

// FAULT: the reader's list of unions is not brought up to a change that
// puts it into a union or takes it out of one.
#[test]
fn the_readers_list_follows_its_being_added_to_a_union_and_taken_out_of_one() {
    for reader in READERS {
        let mut world = World::start(reader);
        let query = Prepared::new("{ unions { account yours } }");
        let open = world.open(&query);
        world.follow();
        world.items(open);
        world.read();
        // Added to guild.
        world.union_mut("guild").members = vec![(OTHER, 5), (reader, 9)];
        world.members_changed("guild");
        assert_eq!(
            query.field(&world.item(open).answer, "unions"),
            json!([
                { "account": "tradeunion", "yours": held(reader) },
                { "account": "guild", "yours": 9 }
            ]),
            "{reader}"
        );
        assert_eq!(world.read(), ["union guild at 41"], "{reader}");
        // Taken out of tradeunion.
        world.union_mut("tradeunion").members = vec![(OTHER, 20)];
        world.members_changed("tradeunion");
        assert_eq!(
            query.field(&world.item(open).answer, "unions"),
            json!([{ "account": "guild", "yours": 9 }]),
            "{reader}"
        );
        assert_eq!(world.read(), ["union tradeunion at 42"], "{reader}");
    }
}

// WHERE NOTHING WAS SAID (the node told this plugin of no event): what
// is held stays as it is until a view says to read again.
// FAULT: `check` reads nothing, or not what is held; it reads what is not
// held; a motion's change is said with no event and no read.
#[test]
fn with_nothing_said_a_change_is_seen_when_a_view_says_to_read_again() {
    for reader in READERS {
        let mut world = World::start(reader);
        let (motions, waiting, old) = (
            motions_query("tradeunion"),
            awaiting_query(),
            motion_query("1"),
        );
        let (a, b, c) = (world.open(&motions), world.open(&waiting), world.open(&old));
        world.follow();
        for open in [a, b] {
            world.items(open);
        }
        let old_before = world.item(c);
        world.read();
        // Another member votes; a block passes; the subscription says a block with no event of ours.
        let third = if reader == READABLE { HASHED } else { READABLE };
        world.motions[1].votes.push((third, true));
        world.block = 44;
        world.update(vec![]);
        assert_eq!(world.items(a).len() + world.items(b).len(), 0, "{reader}");
        assert_eq!(world.read(), Vec::<String>::new(), "{reader}");
        // THE VIEW SAYS TO READ AGAIN: what is held is read once (the list, its union with its motions, the
        // one motion no union lists), and the tally is the chain's.
        assert_eq!(world.check(), Ok(()));
        assert_eq!(
            world.read(),
            [
                format!("unionsOf {reader}"),
                "union tradeunion".to_string(),
                "motion 1".to_string()
            ],
            "{reader}"
        );
        let item = world.item(a);
        assert_eq!((item.block, item.followed), (44, true), "{reader}");
        let m = &motions.field(&item.answer, "motions")[0];
        assert_eq!(
            (&m["yes"], &m["passed"]),
            (&json!(20 + held(third)), &json!(20 + held(third) > 24)),
            "{reader}"
        );
        // (What did not change is said as of the block it was read again at, and is the same.)
        let old_again = world.items(c);
        assert_eq!(old_again.len(), 1, "{reader}");
        assert_eq!(
            (old_again[0].block, &old_again[0].answer),
            (44, &old_before.answer),
            "{reader}"
        );
        // A read that fails: the call says why, and what was held stays.
        world.fail = Some("the node did not answer");
        assert_eq!(world.check(), Err("the node did not answer".to_string()));
        let again = world.open(&motions);
        assert_eq!(world.item(again).answer, item.answer, "{reader}");
    }
}

// FAULT: the plugin pauses (`sleep`) while nobody is signed in, or after a
// subscription that ended before it said anything; it subscribes for
// nobody; it does not subscribe again when a subscription ends.
// (`World::serve` fails the test on any call of the host that is not a
// read or a subscription: a pause is one.)
#[test]
fn nothing_pauses_with_nobody_signed_in_or_after_a_subscription_that_ended() {
    // NOBODY SIGNED IN: nothing is asked of the host at sign-in or by a query, and the query says so.
    let mut world = World::start("");
    assert_eq!(world.subscriptions.len(), 0);
    let query = unions_query();
    let open = world.open(&query);
    let item = world.item(open);
    assert_eq!(
        query.failure(&item.answer).as_deref(),
        Some("not-signed-in")
    );
    assert!(!item.followed);
    assert_eq!((world.subscriptions.len(), world.read().len()), (0, 0));
    for reader in READERS {
        // SIGNED IN: one subscription from the sign-in on, with no query open.
        let mut world = World::start(reader);
        assert_eq!(world.subscriptions.len(), 1, "{reader}");
        // IT ENDS BEFORE IT SAID ANYTHING: the next is asked for at once, and nothing else is.
        let first = world.subscriptions[0].0;
        broker::reply(
            plugin,
            first,
            ERROR,
            psio::to_pssz(&"host: no-place".to_string()),
        );
        world.serve();
        assert_eq!(world.subscriptions.len(), 2, "{reader}");
        assert_ne!(world.subscriptions[1].0, first);
        // After one that was answered and then ended: the same, and what was followed says it no longer is.
        let query = union_query("tradeunion");
        let open = world.open(&query);
        world.follow();
        assert!(world.item(open).followed, "{reader}");
        let second = world.subscriptions[1].0;
        broker::reply(
            plugin,
            second,
            ERROR,
            psio::to_pssz(&"host: closed".to_string()),
        );
        world.serve();
        assert_eq!(world.subscriptions.len(), 3, "{reader}");
        assert!(!world.item(open).followed, "{reader}");
        world.follow();
        assert!(world.item(open).followed, "{reader}");
        // A query that is let go of asks nothing and ends nothing.
        world.withdraw(open);
        assert_eq!(world.subscriptions.len(), 3, "{reader}");
    }
}

// FAULT: a read that failed is the answer for good; its reason is not
// said; what one account read is shown to the next.
#[test]
fn a_read_that_failed_is_said_and_tried_again_and_another_account_starts_from_nothing() {
    for reader in READERS {
        let mut world = World::start(reader);
        world.fail = Some("the node did not answer");
        let query = unions_query();
        let open = world.open(&query);
        let item = world.item(open);
        assert_eq!(query.field(&item.answer, "unions"), Value::Null);
        assert_eq!(
            query.failure(&item.answer).as_deref(),
            Some("the node did not answer"),
            "{reader}"
        );
        assert_eq!(world.read(), [format!("unionsOf {reader}")]);
        // The node answers again. A query that is opened reads again.
        world.fail = None;
        let again = world.open(&query);
        let item = world.item(again);
        assert_eq!(query.failure(&item.answer), None, "{reader}");
        assert_eq!(
            query.field(&item.answer, "unions")[0]["yours"],
            json!(held(reader))
        );
        // (The first one, still open, is answered too.)
        assert_eq!(world.item(open).answer, item.answer);
        // ANOTHER ACCOUNT SIGNS IN on the same instance: nothing of the first is said to it.
        broker::login(plugin, OTHER, "union-vote", &"07".repeat(32));
        world.serve();
        world.read();
        let third = world.open(&query);
        let unions = query.field(&world.item(third).answer, "unions");
        let accounts: Vec<&str> = unions
            .as_array()
            .unwrap()
            .iter()
            .map(|u| u["account"].as_str().unwrap())
            .collect();
        assert_eq!(accounts, ["tradeunion", "guild"], "{reader}");
        assert_eq!(
            (&unions[0]["yours"], &unions[1]["yours"]),
            (&json!(20), &json!(5))
        );
        assert_eq!(
            world.read(),
            [
                format!("unionsOf {OTHER}"),
                "union tradeunion".to_string(),
                "union guild".to_string()
            ],
            "{reader}"
        );
        // WHAT THE NODE STILL SAYS ON THE FIRST ACCOUNT'S SUBSCRIPTION is nobody's: nothing is told or read
        // for an event on it, and its ending neither asks for another nor says the new one is not followed.
        let (old, new) = (
            world.subscriptions[0].0,
            world.subscriptions.last().unwrap().0,
        );
        assert_ne!(old, new, "{reader}");
        assert!(world
            .subscriptions
            .last()
            .unwrap()
            .1
            .contains(&format!("unionsOf(member: \"{OTHER}\")")));
        world.follow();
        assert!(world.item(third).followed, "{reader}");
        let asked = world.subscriptions.len();
        world.told.clear();
        if reader == READABLE {
            let update = Update {
                block: world.block + 1,
                answer: None,
                events: vec![members_event("guild")],
            };
            broker::reply(plugin, old, NEXT, psio::to_pssz(&update));
            world.serve();
            // (And the node is told to stop sending it.)
            assert_eq!(world.let_go, [old]);
        } else {
            broker::reply(
                plugin,
                old,
                ERROR,
                psio::to_pssz(&"host: closed".to_string()),
            );
        }
        world.serve();
        assert_eq!((world.told.len(), world.read().len()), (0, 0), "{reader}");
        assert_eq!(world.subscriptions.len(), asked, "{reader}");
        assert_eq!(world.items(third).len(), 0, "{reader}");
    }
}

// FAULT: with a host that has no stamped read, nothing is answered.
#[test]
fn a_host_with_no_stamped_read_is_asked_the_plain_way() {
    for reader in READERS {
        let mut world = World::start(reader);
        world.plain = true;
        let query = unions_query();
        let open = world.open(&query);
        let item = world.item(open);
        assert_eq!(query.failure(&item.answer), None, "{reader}");
        assert_eq!(
            query.field(&item.answer, "unions")[0]["yours"],
            json!(held(reader)),
            "{reader}"
        );
        // (Such a host does not say which block its answer is of.)
        assert_eq!(item.block, 0, "{reader}");
        assert_eq!(
            world.read(),
            [format!("unionsOf {reader}"), "union tradeunion".to_string()],
            "{reader}"
        );
    }
}

// FAULT: with nobody signed in a union or a motion, which anybody may read, is not read; somebody is said to be
// the reader; it says it is kept current; `check` refuses or reads nothing.
#[test]
fn what_is_public_is_answered_with_nobody_signed_in() {
    let mut world = World::start("");
    let (union, motion) = (union_query("tradeunion"), motion_query("2"));
    let (a, b) = (world.open(&union), world.open(&motion));
    let item = world.item(a);
    let said = union.field(&item.answer, "union");
    assert_eq!(
        (&said["account"], &said["totalVotes"], &said["yours"]),
        (&json!("tradeunion"), &json!(48), &json!(0))
    );
    let you: Vec<bool> = said["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|member| member["you"].as_bool().unwrap())
        .collect();
    assert_eq!(you, [false, false, false]);
    assert!(!item.followed);
    let item = world.item(b);
    let said = motion.field(&item.answer, "motion");
    assert_eq!(
        (&said["id"], &said["yes"], &said["voted"], &said["youMoved"]),
        (&json!("2"), &json!(20), &json!(""), &json!(false))
    );
    // (The motion is one the union lists: it was read with its union.)
    assert_eq!(world.read(), ["union tradeunion"]);
    // Nothing is followed for nobody.
    assert_eq!(world.subscriptions.len(), 0);
    // A view says to read again: what is held is, and a vote since then is seen.
    world.motions[1].votes.push((HASHED, true));
    assert_eq!(world.check(), Ok(()));
    assert_eq!(world.read(), ["union tradeunion"]);
    let again = motion.field(&world.item(b).answer, "motion");
    assert_eq!(again["yes"], json!(36));
}

// FAULT: an answer that is not of what was asked is shown as if it were: another union under the asked one's
// account, another union's motion among a union's, another motion under the asked id.
#[test]
fn an_answer_that_is_not_of_what_was_asked_is_refused() {
    for reader in READERS {
        for (lie, why) in [
            (
                "union",
                "Union Vote's answer: not the union that was asked about",
            ),
            ("stray", "Union Vote's answer: a motion of another union"),
        ] {
            let mut world = World::start(reader);
            world.lie = Some(lie);
            let query = union_query("tradeunion");
            let open = world.open(&query);
            let item = world.item(open);
            assert_eq!(
                query.field(&item.answer, "union"),
                Value::Null,
                "{reader} {lie}"
            );
            assert_eq!(
                query.failure(&item.answer).as_deref(),
                Some(why),
                "{reader} {lie}"
            );
            // (And none of its motions is said.)
            let motions = motions_query("tradeunion");
            let open = world.open(&motions);
            let item = world.item(open);
            assert_eq!(
                motions.field(&item.answer, "motions"),
                Value::Null,
                "{reader} {lie}"
            );
        }
        let mut world = World::start(reader);
        world.lie = Some("motion");
        let query = motion_query("1");
        let open = world.open(&query);
        let item = world.item(open);
        assert_eq!(query.field(&item.answer, "motion"), Value::Null, "{reader}");
        assert_eq!(
            query.failure(&item.answer).as_deref(),
            Some("Union Vote's answer: not the motion that was asked about"),
            "{reader}"
        );
    }
}

// FAULT: a read that was asked for one account and returns after another signed in is held as the other's: the
// first one's list of unions is the second one's, or a union is not read for the second because the first one's
// late read is taken for it.
#[test]
fn a_read_that_returns_after_another_account_signed_in_is_dropped() {
    for reader in READERS {
        // THE LIST. The node has not answered the first account's read when another signs in.
        let mut world = World::start(reader);
        world.hold = true;
        let query = Prepared::new("{ unions { account yours } }");
        let open = world.open(&query);
        assert_eq!(world.read(), [format!("unionsOf {reader}")], "{reader}");
        broker::login(plugin, OTHER, "union-vote", &"07".repeat(32));
        world.serve();
        // Then it answers. What the first one's read went on to ask (its one union) is answered too, and all
        // of it is dropped: the query, still open, is answered for the second account from reads of its own.
        world.release();
        assert_eq!(
            world.read(),
            [
                "union tradeunion".to_string(),
                format!("unionsOf {OTHER}"),
                "union tradeunion".to_string(),
                "union guild".to_string()
            ],
            "{reader}"
        );
        assert_eq!(
            query.field(&world.item(open).answer, "unions"),
            json!([{ "account": "tradeunion", "yours": 20 }, { "account": "guild", "yours": 5 }]),
            "{reader}"
        );
        // ONE UNION, the same way: it is read again for the second account.
        let mut world = World::start(reader);
        world.hold = true;
        let query = union_query("guild");
        let open = world.open(&query);
        assert_eq!(world.read(), ["union guild"], "{reader}");
        broker::login(plugin, OTHER, "union-vote", &"07".repeat(32));
        world.serve();
        world.release();
        assert_eq!(world.read(), ["union guild"], "{reader}");
        assert_eq!(
            query.field(&world.item(open).answer, "union")["yours"],
            json!(5),
            "{reader}"
        );
        // ONE MOTION, the same way.
        let mut world = World::start(reader);
        world.hold = true;
        let query = motion_query("1");
        let open = world.open(&query);
        assert_eq!(world.read(), ["motion 1"], "{reader}");
        broker::login(plugin, OTHER, "union-vote", &"07".repeat(32));
        world.serve();
        world.release();
        assert_eq!(world.read(), ["motion 1"], "{reader}");
        assert_eq!(
            query.field(&world.item(open).answer, "motion")["id"],
            json!("1"),
            "{reader}"
        );
    }
}

// FAULT: the reader is still listed in a union that no longer acts by motion (the chain's own list of a member's
// unions has only those that do).
#[test]
fn a_union_that_no_longer_acts_by_motion_leaves_the_readers_list() {
    for reader in READERS {
        let mut world = World::start(reader);
        let query = Prepared::new("{ unions { account } }");
        let open = world.open(&query);
        world.follow();
        world.items(open);
        world.union_mut("tradeunion").governed = false;
        world.members_changed("tradeunion");
        assert_eq!(
            query.field(&world.item(open).answer, "unions"),
            json!([]),
            "{reader}"
        );
    }
}

// THE PAGES' OWN QUERIES (../queries/*.graphql, which the build prepares for the site), ANSWERED BY THE PLUGIN:
// the answers' bytes are kept as files (../site-tests/fixtures), and the pages' reading of them is tested from
// those files (../site-tests/read.test.mjs, with the run time and the prepared queries the site is given).
// FAULT: the plugin answers a page's query otherwise than the kept bytes say (a field of the schema or of an
// answer changed and the files were not written again: the pages' test would be reading what no plugin says).
// `PSIO_WRITE_FIXTURES=1` writes the files.
#[test]
fn the_pages_queries_are_answered_as_the_kept_bytes_say() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let text =
        |name: &str| std::fs::read_to_string(format!("{dir}/queries/{name}.graphql")).unwrap();
    let kept = |name: &str, bytes: &[u8]| {
        let file = format!("{dir}/site-tests/fixtures/{name}.bin");
        if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
            std::fs::write(&file, bytes).unwrap();
        }
        assert_eq!(
            std::fs::read(&file)
                .unwrap_or_else(|e| panic!("{file}: {e} (PSIO_WRITE_FIXTURES=1 writes it)")),
            bytes,
            "{name}: the plugin's answer changed: write the files again and run the pages' test"
        );
    };
    // The reader's name is hashed, and the network words accounts by their names.
    let mut world = World::start(HASHED);
    world.names = true;
    for (name, variables) in [
        ("home", "{}"),
        ("union", r#"{"account":"tradeunion"}"#),
        ("motion", r#"{"id":"2"}"#),
        ("members", r#"{"account":"tradeunion"}"#),
        ("asked", r#"{"account":"tradeunion"}"#),
    ] {
        let query = Prepared::new(&text(name));
        let open = world.send("live", psio::to_pssz(&(query.request_with(variables),)));
        let item = world.item(open);
        assert_eq!(query.failure(&item.answer), None, "{name}");
        kept(name, &item.answer);
    }
    // With nobody signed in: the start page's answer is a failure.
    let mut world = World::start("");
    let query = Prepared::new(&text("home"));
    let open = world.open(&query);
    let item = world.item(open);
    assert_eq!(
        query.failure(&item.answer).as_deref(),
        Some("not-signed-in")
    );
    kept("home-nobody", &item.answer);
}
