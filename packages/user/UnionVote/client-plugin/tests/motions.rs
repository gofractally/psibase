//! A UNION'S MOTIONS KEPT CURRENT by what the service says: a motion
//! opened, a vote, a motion's end. Against a played host and a played
//! chain. No node and no broker.
//!
//! THE CHAIN PLAYED HERE ([`Chain`]) keeps unions and motions as the
//! service does, counts a motion as the service counts it (by the votes
//! held now, more than half of all), answers the plugin's reads as the
//! query service does, and SAYS what the service says: each event packed
//! as the service packs it, to the union's account and its members as
//! they are then. The node sends a subscriber the events it is a reader
//! of: [`World::tell`] sends the signed-in account only those.
//!
//! THE RULE EVERY TEST HOLDS ([`World::same_as_read`]): after the events,
//! what each open query was answered is what the plugin answers after it
//! read everything again. So an answer from events is the answer from the
//! chain, as of the same block.
//!
//! The times are whole seconds of the chain, written by hand with their
//! texts (`T0`); the played chain words a time with its own small
//! calendar, not with the plugin's.
//!
//! WHAT A MOTION WOULD SEND is in no event. A query that selects none of
//! it is answered from what the events said, and a motion is then never
//! read by its id (`World::no_motion_read` fails the test on such a read).
//!
//! NOT PLAYED: blocks out of their order. The node sends a subscriber the
//! blocks in order, and after a fork or a gap the plugin is started anew;
//! so a time older than one already heard is never said, and the plugin
//! has no code for it.
//!
//! Each test runs for an account whose name is its number's text and for
//! one whose name is hashed. Each names the fault it is there to catch.

use event_wire::Audience;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::Update;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::stamp::{Stamp, Stamped};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use union_vote_client_plugin::__dispatcher as plugin;
use union_vote_client_plugin::{MotionEndedData, MotionOpenedData, VotedData};

const VIEW: &str = "union-vote/view";
const HASHED: &str = "tkbznonku";
const READABLE: &str = "tkaghnhqw";
const OTHER: &str = "mhcfhrdpw";
/// Somebody who is no member of anything.
const STRANGER: &str = "mallory";
const UNION: &str = "tradeunion";
const READERS: [&str; 2] = [READABLE, HASHED];

/// 14 December 2026, 09:48:00 UTC, in seconds; and three days.
const T0: u32 = 1_797_241_680;
const PERIOD: u32 = 259_200;

fn number(text: &str) -> u64 {
    let number = psibase_names::account_number_from_str(text);
    assert_ne!(number, 0, "{text}");
    number
}

fn written(name: &str) -> String {
    psibase_names::account_number_to_string(number(name))
}

/// A time of the chain as the query service writes it. (Days to a civil
/// date by the well-known count from 1 March of year 0.)
fn iso(seconds: u32) -> String {
    let (days, rest) = ((seconds / 86_400) as i64, seconds % 86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[test]
fn the_times_and_names_are_what_the_tests_take_them_for() {
    // (Each pair worked out apart from this file.)
    assert_eq!(iso(T0), "2026-12-14T09:48:00Z");
    assert_eq!(iso(T0 + PERIOD), "2026-12-17T09:48:00Z");
    assert_eq!(iso(1_797_242_400), "2026-12-14T10:00:00Z");
    assert_eq!(iso(1_797_321_600), "2026-12-15T08:00:00Z");
    assert_eq!(iso(1_797_500_879), "2026-12-17T09:47:59Z");
    assert_eq!(written(READABLE), READABLE);
    assert_eq!(written(HASHED), "#lahl5g6q6hxia");
    assert!(written(OTHER).starts_with('#'));
}

// ------------------------------------------------------------- the chain

const OPEN: u8 = 0;
const EXECUTED: u8 = 1;
const EXPIRED: u8 = 2;
const WITHDRAWN: u8 = 3;

#[derive(Clone)]
struct Motion {
    id: u64,
    proposer: &'static str,
    title: String,
    /// Who, yes or no, when.
    votes: Vec<(&'static str, bool, u32)>,
    opened: u32,
    closes: u32,
    state: u8,
    ended: u32,
}

/// One union, its motions, the chain's time and what the service said.
struct Chain {
    members: Vec<(&'static str, u32)>,
    /// Every motion the chain keeps, the oldest first.
    motions: Vec<Motion>,
    now: u32,
    block: u32,
    next: u64,
    /// The most ended motions kept.
    max_past: usize,
    /// Accounts are worded by their names; false: by the text of their numbers.
    names: bool,
    /// What the service said and nobody was sent yet: the readers, and the event's body.
    said: Vec<(Vec<u64>, Vec<u8>)>,
}

impl Chain {
    fn worded(&self, name: &str) -> String {
        match self.names {
            true => name.to_string(),
            false => written(name),
        }
    }

    fn total(&self) -> u64 {
        self.members.iter().map(|(_, votes)| *votes as u64).sum()
    }

    fn weight(&self, who: &str) -> u32 {
        self.members
            .iter()
            .find(|(member, _)| *member == who)
            .map_or(0, |(_, votes)| *votes)
    }

    /// (yes, no): the votes held now by those who said so.
    fn count(&self, motion: &Motion) -> (u64, u64) {
        let said = |yes: bool| -> u64 {
            motion
                .votes
                .iter()
                .filter(|(_, vote, _)| *vote == yes)
                .map(|(who, _, _)| self.weight(who) as u64)
                .sum()
        };
        (said(true), said(false))
    }

    fn passed(&self, motion: &Motion) -> bool {
        self.count(motion).0 * 2 > self.total()
    }

    fn cannot_pass(&self, motion: &Motion) -> bool {
        (self.total() - self.count(motion).1) * 2 <= self.total()
    }

    /// The service says something of a motion: to the union and its members now.
    fn say(&mut self, index: u8, data: Vec<u8>) {
        let mut readers = vec![number(UNION)];
        readers.extend(self.members.iter().map(|(member, _)| number(member)));
        let packed = event_wire::pack(&Audience::Accounts(readers.clone()), index, &data);
        let (_, body) = event_wire::unpack(&packed).unwrap();
        let mut body = body.to_vec();
        body[2..10].copy_from_slice(&number("union-vote").to_le_bytes());
        self.said.push((readers, body));
    }

    /// `propose`: the motions past their period end first; then the new one.
    fn propose(&mut self, proposer: &'static str, title: &str, yes: bool) -> u64 {
        let over: Vec<u64> = self
            .motions
            .iter()
            .filter(|m| m.state == OPEN && self.now >= m.closes)
            .map(|m| m.id)
            .collect();
        for id in over {
            self.end(id, EXPIRED);
        }
        let id = self.next;
        self.next += 1;
        let motion = Motion {
            id,
            proposer,
            title: title.to_string(),
            votes: if yes {
                vec![(proposer, true, self.now)]
            } else {
                Vec::new()
            },
            opened: self.now,
            closes: self.now + PERIOD,
            state: OPEN,
            ended: 0,
        };
        let data = psio::to_pssz(&MotionOpenedData {
            id,
            account: number(UNION),
            proposer: number(proposer),
            title: psio::pssz::BoundedString(title.to_string()),
            opened: motion.opened,
            closes: motion.closes,
            voted_yes: yes,
            votes: if yes { self.weight(proposer) } else { 0 },
            passed: self.passed(&motion),
        });
        self.motions.push(motion);
        self.say(7, data);
        id
    }

    fn vote(&mut self, id: u64, member: &'static str, yes: bool) {
        let now = self.now;
        let at = self.motions.iter().position(|m| m.id == id).unwrap();
        assert!(self.motions[at].state == OPEN && now < self.motions[at].closes);
        assert!(self.weight(member) > 0);
        self.motions[at].votes.push((member, yes, now));
        let motion = self.motions[at].clone();
        let data = psio::to_pssz(&VotedData {
            id,
            account: number(UNION),
            member: number(member),
            yes,
            votes: self.weight(member),
            when: now,
            passed: self.passed(&motion),
            cannot_pass: self.cannot_pass(&motion),
        });
        self.say(8, data);
    }

    /// A motion ends; the oldest ended motions beyond `max_past` are erased.
    fn end(&mut self, id: u64, state: u8) {
        let now = self.now;
        let at = self.motions.iter().position(|m| m.id == id).unwrap();
        self.motions[at].state = state;
        self.motions[at].ended = now;
        let past: Vec<u64> = self
            .motions
            .iter()
            .filter(|m| m.state != OPEN)
            .map(|m| m.id)
            .collect();
        let forgotten: Vec<u64> = past[..past.len().saturating_sub(self.max_past)].to_vec();
        self.motions.retain(|m| !forgotten.contains(&m.id));
        let data = psio::to_pssz(&MotionEndedData {
            id,
            account: number(UNION),
            state,
            ended: now,
            forgotten: psio::pssz::BoundedList(forgotten),
        });
        self.say(9, data);
    }

    // ---- what the query service answers ----

    fn member_view(&self, member: &str, votes: u32) -> Value {
        json!({ "account": self.worded(member), "votes": votes })
    }

    fn union_view(&self) -> Value {
        let total = self.total();
        json!({
            "account": self.worded(UNION), "totalVotes": total.to_string(),
            "needed": (total / 2 + 1).to_string(), "period": PERIOD, "governed": true,
            "changes": 1, "changed": "2026-12-01T10:00:00Z",
            "members": self.members.iter().map(|(m, v)| self.member_view(m, *v)).collect::<Vec<_>>()
        })
    }

    fn motion_view(&self, motion: &Motion) -> Value {
        let (yes, no) = self.count(motion);
        let total = self.total();
        let over = motion.state == OPEN && self.now >= motion.closes;
        let state = match (over, motion.state) {
            (true, _) | (_, EXPIRED) => "expired",
            (_, OPEN) => "open",
            (_, EXECUTED) => "executed",
            _ => "withdrawn",
        };
        json!({
            "id": motion.id.to_string(), "account": self.worded(UNION),
            "proposer": self.worded(motion.proposer), "title": motion.title,
            "opened": iso(motion.opened), "closes": iso(motion.closes),
            "yes": yes.to_string(), "no": no.to_string(), "total": total.to_string(),
            "needed": (total / 2 + 1).to_string(),
            "passed": motion.state == EXECUTED || self.passed(motion),
            "cannotPass": self.cannot_pass(motion),
            "executed": motion.state == EXECUTED,
            "closed": motion.state != OPEN || over,
            "state": state,
            "ended": if motion.state == OPEN { Value::Null } else { json!(iso(motion.ended)) },
            "secondsLeft": if motion.state == OPEN { motion.closes.saturating_sub(self.now) } else { 0 },
            "votes": motion.votes.iter()
                .map(|(member, yes, when)| json!({ "member": self.worded(member), "yes": yes,
                    "votes": self.weight(member), "when": iso(*when) }))
                .collect::<Vec<_>>(),
            "notVoted": self.members.iter()
                .filter(|(member, _)| !motion.votes.iter().any(|(who, _, _)| who == member))
                .map(|(member, votes)| self.member_view(member, *votes))
                .collect::<Vec<_>>(),
            "actions": [{ "sender": self.worded(UNION), "service": "tokens",
                "method": "credit", "rawData": format!("0a0b{:02x}", motion.id) }]
        })
    }

    fn answer(&self, query: &str) -> String {
        let argument = |name: &str| -> String {
            let from = query.find(&format!("{name}: \"")).unwrap() + name.len() + 3;
            query[from..from + query[from..].find('"').unwrap()].to_string()
        };
        let data = if query.contains(" unionsOf(member:") {
            let member = number(&argument("member"));
            let mine = self.members.iter().any(|(m, _)| number(m) == member);
            json!({ "unionsOf": if mine { vec![json!({ "account": self.worded(UNION) })] } else { vec![] } })
        } else if query.contains(" union(account:") {
            assert_eq!(number(&argument("account")), number(UNION), "{query}");
            json!({
                "union": self.union_view(),
                "motionsOf": self.motions.iter().rev().map(|m| self.motion_view(m)).collect::<Vec<_>>()
            })
        } else if query.contains(" motion(id:") {
            let id: u64 = argument("id").parse().unwrap();
            json!({ "motion": self.motions.iter().find(|m| m.id == id).map(|m| self.motion_view(m)) })
        } else {
            panic!("the plugin asked the chain {query}");
        };
        json!({ "data": data }).to_string()
    }
}

// ------------------------------------------------------------- the host

struct World {
    chain: Chain,
    reader: &'static str,
    /// Every read fails, with these words.
    fail: Option<&'static str>,
    /// The host says no block of a read or of an update.
    unstamped: bool,
    /// The reads the plugin had the host make, each said by its first field and argument.
    reads: Vec<String>,
    /// A read of a motion by its id fails the test.
    no_motion_read: bool,
    subscription: Option<u64>,
    replies: BTreeMap<u64, Envelope>,
    items: BTreeMap<u64, Vec<Live>>,
    next: u64,
}

impl World {
    /// tradeunion: READABLE 12, HASHED 16, OTHER 20 (48 votes, 25 pass). Motion 2 is open since `T0`,
    /// and OTHER said yes to it when it opened it. The chain's time is ten minutes later.
    fn start(reader: &'static str) -> World {
        broker::reset();
        broker::login(plugin, "", "union-vote", &"07".repeat(32));
        broker::login(plugin, reader, "union-vote", &"07".repeat(32));
        let mut world = World {
            chain: Chain {
                members: vec![(READABLE, 12), (HASHED, 16), (OTHER, 20)],
                motions: vec![Motion {
                    id: 2,
                    proposer: OTHER,
                    title: "Pay 500 to printer".to_string(),
                    votes: vec![(OTHER, true, T0)],
                    opened: T0,
                    closes: T0 + PERIOD,
                    state: OPEN,
                    ended: 0,
                }],
                now: T0 + 600,
                block: 40,
                next: 3,
                max_past: 32,
                names: false,
                said: Vec::new(),
            },
            reader,
            fail: None,
            unstamped: false,
            reads: Vec::new(),
            no_motion_read: false,
            subscription: None,
            replies: BTreeMap::new(),
            items: BTreeMap::new(),
            next: 100,
        };
        world.serve();
        world
    }

    fn stamp(&self) -> Option<Stamp> {
        (!self.unstamped).then(|| Stamp {
            number: self.chain.block,
            id: "ab".repeat(32),
        })
    }

    /// Answers what the plugin asks of the host until nothing more comes.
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
                    continue;
                }
                let id = envelope.request;
                match envelope.method.as_str() {
                    method @ ("read" | "read_at") => {
                        let query = if method == "read" {
                            let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                            String::from_utf8(a.request.body).unwrap()
                        } else {
                            let a: args::read_at = psio::from_pssz(&envelope.body).unwrap();
                            String::from_utf8(a.request.body).unwrap()
                        };
                        let argument = |name: &str| -> String {
                            let from = query.find(&format!("{name}: \"")).unwrap() + name.len() + 3;
                            query[from..from + query[from..].find('"').unwrap()].to_string()
                        };
                        self.reads.push(if query.contains(" unionsOf(") {
                            "unionsOf".to_string()
                        } else if query.contains(" union(") {
                            "union".to_string()
                        } else {
                            assert!(
                                !self.no_motion_read,
                                "the plugin read motion {} by its id",
                                argument("id")
                            );
                            format!("motion {}", argument("id"))
                        });
                        if let Some(words) = self.fail {
                            broker::reply(plugin, id, ERROR, psio::to_pssz(&words.to_string()));
                            continue;
                        }
                        let read = Stamped {
                            body: self.chain.answer(&query).into_bytes(),
                            block: self.stamp(),
                        };
                        broker::reply(plugin, id, OK, psio::to_pssz(&read));
                    }
                    "subscribe" => self.subscription = Some(id),
                    psibase_client_plugin::envelope::CANCEL => {}
                    other => panic!("the plugin asked the host for {other}"),
                }
            }
        }
        panic!("the plugin never came to rest");
    }

    /// The node's next message on the subscription, of the chain's block now, with `events`.
    fn update(&mut self, events: Vec<Vec<u8>>) {
        let update = Update {
            block: if self.unstamped { 0 } else { self.chain.block },
            answer: None,
            events,
        };
        broker::reply(
            plugin,
            self.subscription.expect("a subscription"),
            NEXT,
            psio::to_pssz(&update),
        );
        self.serve();
    }

    /// The node answers the subscription: the service's events come from now on.
    fn follow(&mut self) {
        self.update(vec![]);
    }

    /// A NEW BLOCK, `seconds` later.
    fn block(&mut self, seconds: u32) {
        self.chain.block += 1;
        self.chain.now += seconds;
    }

    /// THE NODE SENDS what the service said since last time, as one block's events: to the signed-in
    /// account those it is a reader of, and no other. How many it was sent.
    fn tell(&mut self) -> usize {
        let me = number(self.reader);
        let events: Vec<Vec<u8>> = std::mem::take(&mut self.chain.said)
            .into_iter()
            .filter(|(readers, _)| readers.contains(&me))
            .map(|(_, body)| body)
            .collect();
        let sent = events.len();
        if sent > 0 {
            self.update(events);
        }
        sent
    }

    fn send(&mut self, method: &str, body: Vec<u8>) -> u64 {
        self.next += 1;
        let request = self.next;
        broker::request(plugin, VIEW, request, method, body);
        self.serve();
        request
    }

    fn open(&mut self, query: &Prepared) -> u64 {
        self.send("live", psio::to_pssz(&(query.request(),)))
    }

    fn items(&mut self, request: u64) -> Vec<Live> {
        self.serve();
        self.items.remove(&request).unwrap_or_default()
    }

    /// The one item that came since last asked.
    fn item(&mut self, request: u64) -> Live {
        let mut items = self.items(request);
        assert_eq!(items.len(), 1, "one answer");
        items.pop().unwrap()
    }

    fn check(&mut self) -> Result<(), String> {
        let request = self.send("check", psio::to_pssz(&()));
        let reply = self.replies.remove(&request).expect("an answer");
        match reply.method == OK {
            true => Ok(()),
            false => Err(psio::from_pssz::<String>(&reply.body).unwrap()),
        }
    }

    fn read(&mut self) -> Vec<String> {
        std::mem::take(&mut self.reads)
    }

    /// THE RULE: the open queries `open` (each with what it was last answered) are answered the same
    /// after the plugin read everything again from the chain as it is. (An answer that is the same is
    /// not sent again: so nothing comes.)
    #[track_caller]
    fn same_as_read(&mut self, open: &[(&Prepared, u64, &Live)], what: &str) {
        assert_eq!(self.check(), Ok(()), "{what}");
        for (query, request, last) in open {
            for item in self.items(*request) {
                assert_eq!(
                    query.read(&item.answer),
                    query.read(&last.answer),
                    "{what}: the answer after a read (left) is not the answer from the events (right)"
                );
                assert_eq!(
                    (item.block, item.followed, item.pending),
                    (last.block, last.followed, last.pending),
                    "{what}"
                );
            }
        }
        self.read();
    }
}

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
        let values = psio::graphql::variables_from_json("{}").unwrap();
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

const MOTION: &str = "id union unionNumber proposer title opened closes yes no total needed passed cannotPass executed closed state ended secondsLeft voted youMoved votes { member number yes votes when } notVoted { account number votes you } actions { sender service method rawData }";

fn motions_query() -> Prepared {
    Prepared::new(&format!("{{ motions(union: \"{UNION}\") {{ {MOTION} }} }}"))
}
fn motion_query(id: u64) -> Prepared {
    Prepared::new(&format!("{{ motion(id: \"{id}\") {{ {MOTION} }} }}"))
}
/// A union's motions as a list shows them: everything but what they would send.
const LISTED: &str = "id union unionNumber proposer title opened closes yes no total needed passed cannotPass executed closed state ended secondsLeft voted youMoved votes { member number yes votes when } notVoted { account number votes you }";

fn listed_query() -> Prepared {
    Prepared::new(&format!("{{ motions(union: \"{UNION}\") {{ {LISTED} }} }}"))
}
fn awaiting_query() -> Prepared {
    Prepared::new("{ awaiting { id title yes no passed closed state secondsLeft voted } }")
}
fn union_query() -> Prepared {
    Prepared::new(&format!(
        "{{ union(account: \"{UNION}\") {{ account totalVotes needed yours }} }}"
    ))
}

/// The other of the two readers.
fn third(reader: &str) -> &'static str {
    if reader == READABLE {
        HASHED
    } else {
        READABLE
    }
}

fn weight(who: &str) -> u64 {
    match who {
        READABLE => 12,
        HASHED => 16,
        _ => 20,
    }
}

fn ids(list: &Value) -> Vec<String> {
    list.as_array()
        .expect("a list")
        .iter()
        .map(|m| m["id"].as_str().unwrap().to_string())
        .collect()
}

// ------------------------------------------------------------- the tests

// FAULT: another member's vote is not shown until something is pressed, or
// is shown by reading the chain again; its votes are counted by heads, or
// twice; `passed` is not the service's count; the member stays among
// those who have not voted; the time left is not the chain's at the vote.
#[test]
fn a_vote_is_shown_with_nothing_pressed_and_nothing_read() {
    for reader in READERS {
        let mut world = World::start(reader);
        let (motions, one, waiting) = (motions_query(), motion_query(2), awaiting_query());
        let (a, b, c) = (world.open(&motions), world.open(&one), world.open(&waiting));
        world.follow();
        for open in [a, b, c] {
            world.items(open);
        }
        world.read();

        // THE OTHER MEMBER VOTES YES, a minute later: 20 and its votes are yes.
        let voter = third(reader);
        world.block(60);
        world.chain.vote(2, voter, true);
        assert_eq!(world.tell(), 1, "{reader}");
        assert_eq!(
            world.read(),
            Vec::<String>::new(),
            "{reader}: something was read"
        );
        let (ia, ib, ic) = (world.item(a), world.item(b), world.item(c));
        let m = &motions.field(&ia.answer, "motions")[0];
        let yes = 20 + weight(voter);
        assert_eq!(
            (&m["yes"], &m["no"], &m["passed"], &m["cannotPass"]),
            (&json!(yes), &json!(0), &json!(yes > 24), &json!(false)),
            "{reader}"
        );
        assert_eq!(
            (&m["secondsLeft"], &m["closed"], &m["state"], &m["voted"]),
            (
                &json!(PERIOD - 660),
                &json!(false),
                &json!("open"),
                &json!("")
            ),
            "{reader}"
        );
        assert_eq!(
            m["votes"][1],
            json!({ "member": written(voter), "number": written(voter), "yes": true,
                "votes": weight(voter), "when": "2026-12-14T09:59:00Z" }),
            "{reader}"
        );
        assert_eq!(
            m["notVoted"],
            json!([{ "account": written(reader), "number": written(reader),
                "votes": weight(reader), "you": true }]),
            "{reader}"
        );
        assert_eq!((ia.block, ia.followed), (41, true), "{reader}");
        assert_eq!(one.field(&ib.answer, "motion"), *m, "{reader}");
        // (It still waits for the reader.)
        assert_eq!(
            ids(&waiting.field(&ic.answer, "awaiting")),
            ["2"],
            "{reader}"
        );
        world.same_as_read(
            &[(&motions, a, &ia), (&one, b, &ib), (&waiting, c, &ic)],
            reader,
        );

        // THE READER'S OWN VOTE, no, from another device: it is told as any member's is.
        world.block(30);
        world.chain.vote(2, reader, false);
        assert_eq!(world.tell(), 1);
        assert_eq!(world.read(), Vec::<String>::new(), "{reader}");
        let (ia, ib, ic) = (world.item(a), world.item(b), world.item(c));
        let m = &motions.field(&ia.answer, "motions")[0];
        assert_eq!(
            (&m["yes"], &m["no"], &m["voted"], &m["notVoted"]),
            (
                &json!(yes),
                &json!(weight(reader)),
                &json!("no"),
                &json!([])
            ),
            "{reader}"
        );
        assert_eq!(
            ids(&waiting.field(&ic.answer, "awaiting")),
            Vec::<String>::new()
        );
        world.same_as_read(
            &[(&motions, a, &ia), (&one, b, &ib), (&waiting, c, &ic)],
            reader,
        );

        // THE SAME EVENT AGAIN (the node sent the block twice): nothing changes.
        let again = psio::to_pssz(&VotedData {
            id: 2,
            account: number(UNION),
            member: number(voter),
            yes: true,
            votes: weight(voter) as u32,
            when: world.chain.now,
            passed: true,
            cannot_pass: false,
        });
        world.chain.block += 1;
        world.chain.say(8, again);
        assert_eq!(world.tell(), 1);
        assert_eq!(
            world.items(a).len() + world.items(b).len() + world.items(c).len(),
            0,
            "{reader}: a vote was counted twice"
        );
    }
}

// FAULT: `cannotPass` is worked out by the plugin, or never said.
#[test]
fn that_a_motion_can_no_longer_pass_is_the_services_word() {
    for reader in READERS {
        let mut world = World::start(reader);
        let motions = motions_query();
        let a = world.open(&motions);
        world.follow();
        world.items(a);
        // A motion nobody voted on; then HASHED and READABLE (28 of 48) say no: 20 are left, not more than half.
        world.block(10);
        let id = world.chain.propose(OTHER, "Buy a van", false);
        world.tell();
        world.items(a);
        world.block(10);
        world.chain.vote(id, HASHED, false);
        world.tell();
        let first = world.item(a);
        assert_eq!(
            motions.field(&first.answer, "motions")[0]["cannotPass"],
            json!(false),
            "{reader}"
        );
        world.block(10);
        world.chain.vote(id, READABLE, false);
        world.tell();
        let last = world.item(a);
        let m = &motions.field(&last.answer, "motions")[0];
        assert_eq!(
            (&m["id"], &m["no"], &m["cannotPass"], &m["passed"]),
            (
                &json!(id.to_string()),
                &json!(28),
                &json!(true),
                &json!(false)
            ),
            "{reader}"
        );
        world.same_as_read(&[(&motions, a, &last)], reader);
    }
}

// FAULT: a motion that was opened is not shown until something is pressed;
// it is not the first of its union's; it is shown without what it would
// send, or what it would send is read more than once, or is read though
// no query shows the motion; the proposer's yes is not counted; it does
// not wait for the reader.
#[test]
fn a_motion_opened_is_shown_and_what_it_would_send_is_read_once() {
    for reader in READERS {
        // WITH NO QUERY THAT SHOWS A MOTION: the event is taken and nothing is read.
        let mut world = World::start(reader);
        let union = union_query();
        let u = world.open(&union);
        world.follow();
        world.items(u);
        world.read();
        world.block(120);
        let id = world.chain.propose(OTHER, "Buy a van", true);
        assert_eq!(id, 3);
        assert_eq!(world.tell(), 1);
        assert_eq!(world.read(), Vec::<String>::new(), "{reader}");
        // (What the union query shows is the same, as of the block that was heard.)
        let first = world.item(u);
        assert_eq!((first.block, first.followed), (41, true), "{reader}");

        // A QUERY THAT SHOWS IT IS OPENED: the motion is read, by its id, once.
        let (motions, waiting) = (motions_query(), awaiting_query());
        let a = world.open(&motions);
        assert_eq!(world.read(), ["motion 3"], "{reader}");
        let ia = world.item(a);
        let list = motions.field(&ia.answer, "motions");
        assert_eq!(ids(&list), ["3", "2"], "{reader}");
        // (Which unions the reader is in was never asked: that is read. The union that is held is not.)
        let c = world.open(&waiting);
        assert_eq!(world.read(), ["unionsOf"], "{reader}");
        let ic = world.item(c);
        assert_eq!(ids(&waiting.field(&ic.answer, "awaiting")), ["3", "2"]);

        // WITH THE QUERIES OPEN, the next motion: shown with nothing pressed, after ONE read of it.
        world.block(60);
        let next = world.chain.propose(third(reader), "Rent a hall", false);
        assert_eq!(world.tell(), 1);
        assert_eq!(world.read(), ["motion 4"], "{reader}");
        let (ia, ic) = (world.item(a), world.item(c));
        let list = motions.field(&ia.answer, "motions");
        assert_eq!(ids(&list), ["4", "3", "2"], "{reader}");
        let m = &list[0];
        assert_eq!(
            (&m["title"], &m["proposer"], &m["opened"], &m["closes"]),
            (
                &json!("Rent a hall"),
                &json!(written(third(reader))),
                &json!("2026-12-14T10:01:00Z"),
                &json!("2026-12-17T10:01:00Z")
            ),
            "{reader}"
        );
        assert_eq!(
            (
                &m["yes"],
                &m["total"],
                &m["needed"],
                &m["passed"],
                &m["youMoved"],
                &m["voted"]
            ),
            (
                &json!(0),
                &json!(48),
                &json!(25),
                &json!(false),
                &json!(false),
                &json!("")
            ),
            "{reader}"
        );
        assert_eq!(
            m["actions"],
            json!([{ "sender": written(UNION), "service": "tokens", "method": "credit",
                "rawData": [10, 11, next] }]),
            "{reader}"
        );
        // The one before it, opened with its proposer's yes: 20 of 48.
        assert_eq!(
            (
                &list[1]["yes"],
                &list[1]["votes"][0]["member"],
                &list[1]["secondsLeft"]
            ),
            (&json!(20), &json!(written(OTHER)), &json!(PERIOD - 60)),
            "{reader}"
        );
        assert_eq!((ia.block, ia.followed), (42, true), "{reader}");
        assert_eq!(ids(&waiting.field(&ic.answer, "awaiting")), ["4", "3", "2"]);
        world.same_as_read(&[(&motions, a, &ia), (&waiting, c, &ic)], reader);

        // A VOTE ON A MOTION THAT WAS HEARD OF AND IS READ NOW: counted once.
        world.block(5);
        world.chain.vote(next, OTHER, true);
        world.tell();
        assert_eq!(world.read(), Vec::<String>::new(), "{reader}");
        let ia = world.item(a);
        assert_eq!(motions.field(&ia.answer, "motions")[0]["yes"], json!(20));
        world.items(c);
    }
}

// FAULT: a motion that was opened is shown only after it was read by its
// id (every member's device then asks the node once for every motion);
// or it is shown otherwise than the service said it: without its
// proposer's yes, with the proposer among those who have not voted, not
// passed though the service counted it passed, not the reader's own
// though the reader moved it.
#[test]
fn a_motion_opened_is_shown_as_the_service_said_it_with_nothing_read() {
    for reader in READERS {
        let mut world = World::start(reader);
        let (list, waiting) = (listed_query(), awaiting_query());
        let (a, c) = (world.open(&list), world.open(&waiting));
        world.follow();
        for open in [a, c] {
            world.items(open);
        }
        world.read();
        world.no_motion_read = true;

        // ANOTHER MEMBER OPENS A MOTION, with its yes (20 of 48), twelve minutes after `T0`.
        world.block(120);
        let id = world.chain.propose(OTHER, "Buy a van", true);
        assert_eq!((id, world.tell()), (3, 1));
        assert_eq!(world.read(), Vec::<String>::new(), "{reader}");
        let (ia, ic) = (world.item(a), world.item(c));
        let rows = list.field(&ia.answer, "motions");
        assert_eq!(ids(&rows), ["3", "2"], "{reader}");
        let you = |who: &str| json!({ "account": written(who), "number": written(who), "votes": weight(who), "you": who == reader });
        assert_eq!(
            rows[0],
            json!({
                "id": "3", "union": written(UNION), "unionNumber": written(UNION),
                "proposer": written(OTHER), "title": "Buy a van",
                "opened": "2026-12-14T10:00:00Z", "closes": "2026-12-17T10:00:00Z",
                "yes": 20, "no": 0, "total": 48, "needed": 25,
                "passed": false, "cannotPass": false, "executed": false, "closed": false,
                "state": "open", "ended": "", "secondsLeft": PERIOD, "voted": "", "youMoved": false,
                "votes": [{ "member": written(OTHER), "number": written(OTHER), "yes": true,
                    "votes": 20, "when": "2026-12-14T10:00:00Z" }],
                "notVoted": [you(READABLE), you(HASHED)]
            }),
            "{reader}"
        );
        assert_eq!((ia.block, ia.followed), (41, true), "{reader}");
        assert_eq!(
            ids(&waiting.field(&ic.answer, "awaiting")),
            ["3", "2"],
            "{reader}"
        );
        world.no_motion_read = false;
        world.same_as_read(&[(&list, a, &ia), (&waiting, c, &ic)], reader);
        world.no_motion_read = true;

        // THE READER OPENS ONE, from another device, without a vote: it is the reader's own, and waits for it.
        world.block(60);
        let own = world.chain.propose(reader, "Rent a hall", false);
        assert_eq!(world.tell(), 1);
        assert_eq!(world.read(), Vec::<String>::new(), "{reader}");
        let (ia, ic) = (world.item(a), world.item(c));
        let rows = list.field(&ia.answer, "motions");
        assert_eq!(
            (
                &rows[0]["id"],
                &rows[0]["youMoved"],
                &rows[0]["voted"],
                &rows[0]["yes"]
            ),
            (&json!(own.to_string()), &json!(true), &json!(""), &json!(0)),
            "{reader}"
        );
        assert_eq!(rows[0]["votes"], json!([]), "{reader}");
        assert_eq!(
            rows[0]["notVoted"],
            json!([you(READABLE), you(HASHED), you(OTHER)])
        );
        assert_eq!(rows[0]["secondsLeft"], json!(PERIOD), "{reader}");
        assert_eq!(rows[1]["secondsLeft"], json!(PERIOD - 60), "{reader}");
        assert_eq!(
            ids(&waiting.field(&ic.answer, "awaiting")),
            [own.to_string(), "3".to_string(), "2".to_string()]
        );
        world.no_motion_read = false;
        world.same_as_read(&[(&list, a, &ia), (&waiting, c, &ic)], reader);
    }
}

// FAULT: a motion its proposer's yes alone passes is shown as not passed
// until somebody else votes (the plugin works `passed` out, or drops what
// the service said).
#[test]
fn a_motion_opened_is_passed_when_the_service_counted_it_so() {
    for reader in READERS {
        let mut world = World::start(reader);
        // (OTHER holds 30 of 58 now: its yes alone passes.)
        world.chain.members = vec![(READABLE, 12), (HASHED, 16), (OTHER, 30)];
        let waiting = Prepared::new("{ awaiting { id passed yes } }");
        let c = world.open(&waiting);
        world.follow();
        world.items(c);
        world.no_motion_read = true;
        world.block(60);
        let id = world.chain.propose(OTHER, "Buy a van", true);
        world.tell();
        let ic = world.item(c);
        let rows = waiting.field(&ic.answer, "awaiting");
        assert_eq!(
            (&rows[0]["id"], &rows[0]["passed"], &rows[0]["yes"]),
            (&json!(id.to_string()), &json!(true), &json!(30)),
            "{reader}"
        );
    }
}

// FAULT: the device of a member who only looks at lists asks the node for
// every motion of its unions (a union of ten thousand members: ten
// thousand reads for one motion); or what a motion would send is read
// more than once when its page is opened, or never.
#[test]
fn a_member_who_never_opens_a_motions_page_causes_no_read() {
    for reader in READERS {
        let mut world = World::start(reader);
        let (list, waiting) = (listed_query(), awaiting_query());
        let (a, c) = (world.open(&list), world.open(&waiting));
        world.follow();
        world.read();
        world.no_motion_read = true;
        // A motion is opened, voted on by both others, by the reader, and carried out.
        world.block(60);
        let id = world.chain.propose(OTHER, "Buy a van", true);
        world.tell();
        world.block(60);
        world.chain.vote(id, third(reader), true);
        world.tell();
        world.block(60);
        world.chain.vote(id, reader, false);
        world.tell();
        world.block(60);
        world.chain.end(id, EXECUTED);
        world.tell();
        assert_eq!(world.read(), Vec::<String>::new(), "{reader}");
        let (ia, ic) = (world.items(a).pop().unwrap(), world.items(c).pop().unwrap());
        let row = list.field(&ia.answer, "motions")[0].clone();
        assert_eq!(
            (
                &row["id"],
                &row["state"],
                &row["yes"],
                &row["no"],
                &row["voted"],
                &row["notVoted"]
            ),
            (
                &json!(id.to_string()),
                &json!("executed"),
                &json!(20 + weight(third(reader))),
                &json!(weight(reader)),
                &json!("no"),
                &json!([])
            ),
            "{reader}"
        );
        assert_eq!(
            ids(&waiting.field(&ic.answer, "awaiting")),
            ["2"],
            "{reader}"
        );

        // THE MOTION'S PAGE IS OPENED: what it would send is read, once; and the rest is as the list said it.
        world.no_motion_read = false;
        let page = motion_query(id);
        let b = world.open(&page);
        assert_eq!(world.read(), [format!("motion {id}")], "{reader}");
        let ib = world.item(b);
        let m = page.field(&ib.answer, "motion");
        assert_eq!(
            m["actions"],
            json!([{ "sender": written(UNION), "service": "tokens", "method": "credit",
                "rawData": [10, 11, id] }]),
            "{reader}"
        );
        for field in [
            "state", "yes", "no", "voted", "votes", "notVoted", "ended", "passed",
        ] {
            assert_eq!(m[field], row[field], "{reader}: {field}");
        }
        let again = world.open(&page);
        world.item(again);
        assert_eq!(world.read(), Vec::<String>::new(), "{reader}: read twice");
        world.same_as_read(
            &[(&list, a, &ia), (&waiting, c, &ic), (&page, b, &ib)],
            reader,
        );
    }
}

// FAULT: of two open queries that both show what a motion would send, the
// one whose read is under way for the other is answered at once, without
// it: a page shows, for a moment, a motion that sends nothing.
#[test]
fn no_answer_goes_out_while_what_it_lacks_is_being_read() {
    for reader in READERS {
        let mut world = World::start(reader);
        let motions = motions_query();
        let sends = Prepared::new(&format!(
            "{{ motions(union: \"{UNION}\") {{ id actions {{ method }} }} }}"
        ));
        let (a, b) = (world.open(&motions), world.open(&sends));
        world.follow();
        for open in [a, b] {
            world.items(open);
        }
        world.read();
        world.block(60);
        let id = world.chain.propose(OTHER, "Buy a van", false);
        assert_eq!(world.tell(), 1);
        assert_eq!(world.read(), [format!("motion {id}")], "{reader}");
        // (ONE answer each: `item` fails on two.)
        let (ia, ib) = (world.item(a), world.item(b));
        assert_eq!(
            sends.field(&ib.answer, "motions")[0],
            json!({ "id": id.to_string(), "actions": [{ "method": "credit" }] }),
            "{reader}"
        );
        assert_eq!(
            motions.field(&ia.answer, "motions")[0]["actions"][0]["rawData"],
            json!([10, 11, id]),
            "{reader}"
        );
    }
}

// FAULT: a motion carried out, withdrawn or expired stays open on the
// screen until something is pressed; it is said to have ended otherwise
// than it did, or at another time; a motion carried out is not `passed`;
// an ended motion still waits for the reader.
#[test]
fn a_motions_end_is_shown_with_nothing_pressed_and_nothing_read() {
    for reader in READERS {
        let mut world = World::start(reader);
        let (motions, one, waiting) = (motions_query(), motion_query(2), awaiting_query());
        let (a, b, c) = (world.open(&motions), world.open(&one), world.open(&waiting));
        world.follow();
        world.block(60);
        let gone = world.chain.propose(OTHER, "Buy a van", false);
        world.tell();
        for open in [a, b, c] {
            world.items(open);
        }
        world.read();

        // CARRIED OUT, after the vote that passes it. (One block says both.)
        world.block(60);
        world.chain.vote(2, HASHED, true);
        world.chain.end(2, EXECUTED);
        assert_eq!(world.tell(), 2);
        assert_eq!(world.read(), Vec::<String>::new(), "{reader}");
        let (ia, ib, ic) = (world.item(a), world.item(b), world.item(c));
        let m = motions.field(&ia.answer, "motions")[1].clone();
        assert_eq!(
            (
                &m["id"],
                &m["state"],
                &m["executed"],
                &m["closed"],
                &m["passed"]
            ),
            (
                &json!("2"),
                &json!("executed"),
                &json!(true),
                &json!(true),
                &json!(true)
            ),
            "{reader}"
        );
        assert_eq!(
            (&m["ended"], &m["secondsLeft"], &m["yes"]),
            (&json!("2026-12-14T10:00:00Z"), &json!(0), &json!(36)),
            "{reader}"
        );
        assert_eq!(one.field(&ib.answer, "motion"), m, "{reader}");
        assert_eq!(
            ids(&waiting.field(&ic.answer, "awaiting")),
            [gone.to_string()]
        );
        world.same_as_read(
            &[(&motions, a, &ia), (&one, b, &ib), (&waiting, c, &ic)],
            reader,
        );

        // WITHDRAWN by its proposer.
        world.block(60);
        world.chain.end(gone, WITHDRAWN);
        assert_eq!(world.tell(), 1);
        assert_eq!(world.read(), Vec::<String>::new(), "{reader}");
        let (ia, ic) = (world.item(a), world.item(c));
        let m = &motions.field(&ia.answer, "motions")[0];
        assert_eq!(
            (
                &m["state"],
                &m["executed"],
                &m["closed"],
                &m["passed"],
                &m["ended"]
            ),
            (
                &json!("withdrawn"),
                &json!(false),
                &json!(true),
                &json!(false),
                &json!("2026-12-14T10:01:00Z")
            ),
            "{reader}"
        );
        assert_eq!(
            ids(&waiting.field(&ic.answer, "awaiting")),
            Vec::<String>::new()
        );
        world.same_as_read(&[(&motions, a, &ia), (&waiting, c, &ic)], reader);
    }
}

// THE PLUGIN HAS NO CLOCK. A voting period that ends with nobody doing
// anything is told by no event: the motion stays open on the screen until
// the plugin hears the chain's time again, or a view says to read again.
// FAULT: the plugin takes a time from the device; the chain's time said by
// an event about ANOTHER motion is not taken; a motion past its period by
// that time still waits for the reader; its end, when the chain records
// it, is not shown.
#[test]
fn a_period_that_ends_in_silence_shows_at_the_next_thing_heard() {
    for reader in READERS {
        let mut world = World::start(reader);
        let (motions, waiting) = (motions_query(), awaiting_query());
        let (a, c) = (world.open(&motions), world.open(&waiting));
        world.follow();
        // Motion 3 is opened two days after motion 2: it closes two days after it.
        world.block(2 * 86_400);
        let later = world.chain.propose(OTHER, "Buy a van", false);
        world.tell();
        for open in [a, c] {
            world.items(open);
        }
        world.read();

        // MOTION 2'S PERIOD ENDS. Blocks pass and the node says nothing of this service.
        world.block(86_400);
        assert!(world.chain.now > T0 + PERIOD);
        world.update(vec![]);
        assert_eq!(world.tell(), 0);
        assert_eq!(world.items(a).len() + world.items(c).len(), 0, "{reader}");
        assert_eq!(
            world.read(),
            Vec::<String>::new(),
            "{reader}: read because time passed"
        );

        // SOMEBODY VOTES ON THE OTHER MOTION: the event says the chain's time, and motion 2 is past it.
        world.block(60);
        world.chain.vote(later, OTHER, true);
        assert_eq!(world.tell(), 1);
        assert_eq!(world.read(), Vec::<String>::new(), "{reader}");
        let (ia, ic) = (world.item(a), world.item(c));
        let list = motions.field(&ia.answer, "motions");
        assert_eq!(
            (
                &list[1]["id"],
                &list[1]["closed"],
                &list[1]["state"],
                &list[1]["ended"],
                &list[1]["secondsLeft"]
            ),
            (
                &json!("2"),
                &json!(true),
                &json!("expired"),
                &json!(""),
                &json!(0)
            ),
            "{reader}"
        );
        assert_eq!(
            (&list[0]["closed"], &list[0]["secondsLeft"]),
            (&json!(false), &json!(PERIOD - 86_460)),
            "{reader}"
        );
        assert_eq!(
            ids(&waiting.field(&ic.answer, "awaiting")),
            [later.to_string()]
        );
        world.same_as_read(&[(&motions, a, &ia), (&waiting, c, &ic)], reader);

        // THE NEXT `propose` RECORDS ITS END, and says it before the motion it opens.
        world.block(60);
        let newest = world.chain.propose(third(reader), "Rent a hall", false);
        assert_eq!(world.tell(), 2);
        assert_eq!(world.read(), [format!("motion {newest}")], "{reader}");
        let ia = world.item(a);
        let list = motions.field(&ia.answer, "motions");
        assert_eq!(
            ids(&list),
            [newest.to_string(), later.to_string(), "2".to_string()]
        );
        assert_eq!(
            (&list[2]["state"], &list[2]["ended"]),
            (&json!("expired"), &json!(iso(world.chain.now))),
            "{reader}"
        );
        let ic = world.item(c);
        world.same_as_read(&[(&motions, a, &ia), (&waiting, c, &ic)], reader);
    }
}

// FAULT: an ended motion the chain no longer keeps stays in the union's
// list for ever; a query that names it is still answered it though the
// chain has none.
#[test]
fn the_ended_motions_the_chain_no_longer_keeps_leave_the_list() {
    for reader in READERS {
        let mut world = World::start(reader);
        world.chain.max_past = 1;
        let (motions, old) = (motions_query(), motion_query(2));
        let (a, b) = (world.open(&motions), world.open(&old));
        world.follow();
        world.block(60);
        let next = world.chain.propose(OTHER, "Buy a van", false);
        world.tell();
        world.block(60);
        world.chain.end(2, WITHDRAWN);
        world.tell();
        for open in [a, b] {
            world.items(open);
        }
        world.read();
        // The second end: motion 2 is no longer kept.
        world.block(60);
        world.chain.end(next, WITHDRAWN);
        assert!(world.chain.motions.iter().all(|m| m.id != 2));
        assert_eq!(world.tell(), 1);
        assert_eq!(world.read(), Vec::<String>::new(), "{reader}");
        let (ia, ib) = (world.item(a), world.item(b));
        assert_eq!(
            ids(&motions.field(&ia.answer, "motions")),
            [next.to_string()]
        );
        assert_eq!(old.field(&ib.answer, "motion"), Value::Null, "{reader}");
        world.same_as_read(&[(&motions, a, &ia), (&old, b, &ib)], reader);
    }
}

// FAULT: something said in a block that is not after the block a union
// was read at is taken as news: a motion that ended and is no longer kept
// comes back when the node says an older block again.
#[test]
fn what_was_said_before_the_read_is_not_news() {
    for reader in READERS {
        let mut world = World::start(reader);
        world.chain.max_past = 0;
        let motions = motions_query();
        world.follow();
        // Motion 3 is opened and withdrawn; the chain keeps no ended motion.
        world.block(60);
        let gone = world.chain.propose(OTHER, "Buy a van", false);
        let opened = world.chain.said.clone();
        world.block(60);
        world.chain.end(gone, WITHDRAWN);
        world.chain.said.clear();
        // THE UNION IS READ NOW, at block 42: motion 2 and no other.
        let a = world.open(&motions);
        let before = world.item(a);
        assert_eq!(ids(&motions.field(&before.answer, "motions")), ["2"]);
        // The node says block 41 (again, or late): the opening of motion 3.
        world.chain.block = 41;
        world.chain.said = opened;
        assert_eq!(world.tell(), 1);
        assert_eq!(
            world.items(a).len(),
            0,
            "{reader}: a motion that is gone came back"
        );
        world.chain.block = 42;
        world.same_as_read(&[(&motions, a, &before)], reader);
    }
}

// FAULT: with a host that says no block, events are dropped (nothing is
// ever news), or a vote the read already had is counted a second time.
#[test]
fn a_host_that_says_no_block_takes_each_event_once() {
    for reader in READERS {
        let mut world = World::start(reader);
        world.unstamped = true;
        let motions = motions_query();
        let a = world.open(&motions);
        world.follow();
        world.items(a);
        world.block(60);
        world.chain.vote(2, third(reader), true);
        let vote = world.chain.said.clone();
        assert_eq!(world.tell(), 1);
        let item = world.item(a);
        let yes = 20 + weight(third(reader));
        assert_eq!(motions.field(&item.answer, "motions")[0]["yes"], json!(yes));
        // Read again (the read has the vote), and the vote is said once more.
        assert_eq!(world.check(), Ok(()));
        world.items(a);
        world.chain.said = vote;
        assert_eq!(world.tell(), 1);
        assert_eq!(
            world.items(a).len(),
            0,
            "{reader}: the vote was counted twice"
        );
    }
}

// FAULT: somebody who is no member is shown a union's motions as kept
// current; or the plugin takes an event that was not sent to it.
#[test]
fn somebody_who_is_no_member_is_told_nothing_and_reads_when_a_view_says() {
    let mut world = World::start(STRANGER);
    let motions = motions_query();
    let a = world.open(&motions);
    world.follow();
    let first = world.item(a);
    assert!(!first.followed);
    world.read();
    world.block(60);
    world.chain.vote(2, READABLE, true);
    assert_eq!(world.tell(), 0, "the node sent a stranger a union's event");
    world.update(vec![]);
    assert_eq!(world.items(a).len(), 0);
    assert_eq!(world.check(), Ok(()));
    let item = world.item(a);
    assert!(!item.followed);
    assert_eq!(motions.field(&item.answer, "motions")[0]["yes"], json!(32));
}

// FAULT: a motion that was heard of and whose read failed is shown without
// what it would send, or is left out of the list in silence, or its read
// is never tried again.
#[test]
fn a_motion_heard_of_that_cannot_be_read_is_said_so_and_read_when_a_query_opens() {
    for reader in READERS {
        let mut world = World::start(reader);
        let motions = motions_query();
        let a = world.open(&motions);
        world.follow();
        world.items(a);
        world.read();
        world.block(60);
        let id = world.chain.propose(OTHER, "Buy a van", false);
        world.fail = Some("the node did not answer");
        assert_eq!(world.tell(), 1);
        assert_eq!(world.read(), [format!("motion {id}")], "{reader}");
        let item = world.item(a);
        assert_eq!(
            motions.failure(&item.answer).as_deref(),
            Some("the node did not answer"),
            "{reader}"
        );
        // A query that is opened tries again, once.
        world.fail = None;
        let again = world.open(&motions);
        assert_eq!(world.read(), [format!("motion {id}")], "{reader}");
        let item = world.item(again);
        assert_eq!(motions.failure(&item.answer), None, "{reader}");
        assert_eq!(
            ids(&motions.field(&item.answer, "motions")),
            [id.to_string(), "2".to_string()]
        );
    }
}

// FAULT: the plugin reads the service's events by another layout than the
// service packs them by. (The same literals are in the service's chain
// test, `the_events_are_packed_as_the_plugin_reads_them`.)
#[test]
fn the_events_are_read_as_the_service_packs_them() {
    let opened = MotionOpenedData {
        id: 7,
        account: number("tradeunion"),
        proposer: number("dave"),
        title: psio::pssz::BoundedString("Pay the printer".to_string()),
        opened: 1_797_241_680,
        closes: 1_797_500_880,
        voted_yes: true,
        votes: 20,
        passed: false,
    };
    let voted = VotedData {
        id: 7,
        account: number("tradeunion"),
        member: number("erin"),
        yes: true,
        votes: 16,
        when: 1_797_242_400,
        passed: true,
        cannot_pass: false,
    };
    let ended = MotionEndedData {
        id: 7,
        account: number("tradeunion"),
        state: 1,
        ended: 1_797_321_600,
        forgotten: psio::pssz::BoundedList(vec![3, 4]),
    };
    assert_eq!(
        (
            psio::to_hex(&psio::to_pssz(&opened)).as_str(),
            psio::to_hex(&psio::to_pssz(&voted)).as_str(),
            psio::to_hex(&psio::to_pssz(&ended)).as_str()
        ),
        (OPENED_HEX, VOTED_HEX, ENDED_HEX)
    );
    assert_eq!(
        (
            union_vote_client_plugin::MOTION_OPENED_EVENT,
            union_vote_client_plugin::VOTED_EVENT,
            union_vote_client_plugin::MOTION_ENDED_EVENT
        ),
        (7, 8, 9)
    );
}

const OPENED_HEX: &str = "27070000000000000000000AD58C17D71F0000000000580A362750BB1F6BD0AF236B01140000000050617920746865207072696E746572";
const VOTED_HEX: &str = "23070000000000000000000AD58C17D71F000000000000B500011000000020BE1F6B0100";
const ENDED_HEX: &str =
    "1700070000000000000000000AD58C17D71F0180F3206B170003000000000000000400000000000000";
