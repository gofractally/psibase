//! The host the nft plugin's tests play: a node that has NFTs and answers
//! what the plugin asks of the nft service's queries, the subscription to
//! the service's events, transactions, and what the plugin answered its
//! views. No node and no broker.
//!
//! The node here is moved BY THE SERVICE'S OWN TYPES: what a subscriber is
//! sent is `nft::events::Event` packed as the service packs it, and what
//! the plugin's answer is compared with is `nft::events::View`, the
//! service's own fold of those events.
#![allow(dead_code)]

use nft::events::{Event, View};
use nft_client_plugin::__dispatcher as plugin;
use psibase::AccountNumber;
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK, VIEWS};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied, Update};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const VIEW: &str = "nft/view";

/// An account's number.
pub fn number(account: &str) -> u64 {
    AccountNumber::from_exact(account).unwrap().value
}

/// An account's name.
pub fn name(account: u64) -> String {
    AccountNumber::new(account).to_string()
}

/// One event of `service`, as the node sends it to a subscriber: the body
/// the service packed (`event_wire::pack`), with the emitting service and
/// the kind written into it by the node.
pub fn sent_by(service: &str, event: &Event) -> Vec<u8> {
    let packed = event_wire::pack(&event.audience(), event.index(), &event.data());
    let (_, body) = event_wire::unpack(&packed).expect("a packed event");
    let mut body = body.to_vec();
    body[2..10].copy_from_slice(&number(service).to_le_bytes());
    body[17] = 1; // (The kind, in the top byte of the type: a UI event.)
    body
}

/// The same, of the nft service.
pub fn sent(event: &Event) -> Vec<u8> {
    sent_by("nft", event)
}

/// What the node has now: the nft service's rows.
#[derive(Default, Clone)]
pub struct Node {
    pub block: u32,
    /// NFT -> (issuer, owner).
    pub nfts: BTreeMap<u32, (u64, u64)>,
    /// NFT -> (creditor, debitor).
    pub offers: BTreeMap<u32, (u64, u64)>,
    /// account -> its stored choice.
    pub auto_accept: BTreeMap<u64, bool>,
    /// The service refuses `accountView` (as it does for anybody but the
    /// account itself).
    pub refuses: bool,
    /// The most rows `accountView` gives of each list (the service's 1000).
    pub most: usize,
}

impl Node {
    /// The service's `mint`, by `issuer`: the event it emits.
    pub fn mint(&mut self, nft: u32, issuer: &str) -> Event {
        self.nfts.insert(nft, (number(issuer), number(issuer)));
        Event::Minted {
            nft,
            issuer: number(issuer),
        }
    }

    /// The service's `burn`, by the owner.
    pub fn burn(&mut self, nft: u32) -> Event {
        let (_, owner) = self.nfts.remove(&nft).expect("an NFT");
        Event::Burned { nft, owner }
    }

    /// The service's `credit`: the owner offers it to `to`.
    pub fn credit(&mut self, nft: u32, to: &str) -> Event {
        let creditor = self.nfts[&nft].1;
        self.offers.insert(nft, (creditor, number(to)));
        Event::Offered {
            nft,
            creditor,
            debitor: number(to),
            memo: "for you".into(),
        }
    }

    /// The service's `debit`: whoever it is on offer to accepts it.
    pub fn debit(&mut self, nft: u32) -> Event {
        let (creditor, debitor) = self.offers.remove(&nft).expect("an offer");
        self.nfts.get_mut(&nft).unwrap().1 = debitor;
        Event::Accepted {
            nft,
            creditor,
            debitor,
            memo: String::new(),
        }
    }

    /// The service's `uncredit`: the owner takes the offer back.
    pub fn uncredit(&mut self, nft: u32) -> Event {
        let (creditor, debitor) = self.offers.remove(&nft).expect("an offer");
        Event::TakenBack {
            nft,
            creditor,
            debitor,
            memo: "no".into(),
        }
    }

    /// The service's `setAutoDebit`, by `account`.
    pub fn set_auto(&mut self, account: &str, setting: Option<bool>) -> Event {
        match setting {
            Some(setting) => self.auto_accept.insert(number(account), setting),
            None => self.auto_accept.remove(&number(account)),
        };
        Event::AutoAcceptSet {
            account: number(account),
            setting,
        }
    }

    /// The NFTs `user` owns, in the order of the service's index of them
    /// (by issuer, then id).
    fn owned(&self, user: u64) -> Vec<(u32, u64)> {
        let mut rows: Vec<(u32, u64)> = self
            .nfts
            .iter()
            .filter(|(_, (_, owner))| *owner == user)
            .map(|(nft, (issuer, _))| (*nft, *issuer))
            .collect();
        rows.sort_by_key(|(nft, issuer)| (*issuer, *nft));
        rows
    }

    /// What the service's `accountView(user)` says, as the service's own
    /// picture of the account: what the plugin's answer is held to.
    pub fn view(&self, user: &str) -> View {
        let me = number(user);
        let most = self.most;
        let by_me = self.offers.iter().filter(|(_, o)| o.0 == me).take(most);
        let to_me = self.offers.iter().filter(|(_, o)| o.1 == me).take(most);
        View {
            me,
            owned: self
                .owned(me)
                .into_iter()
                .take(most)
                .map(|(nft, _)| nft)
                .collect(),
            offers: by_me.chain(to_me).map(|(nft, o)| (*nft, *o)).collect(),
            auto_accept: self.auto_accept.get(&me).copied(),
        }
    }

    /// The answer to one query of the plugin's (GraphQL text), as JSON.
    fn answer(&self, query: &str) -> String {
        let quoted = |after: &str| -> Option<String> {
            let rest = &query[query.find(after)? + after.len()..];
            Some(rest[..rest.find('"')?].to_string())
        };
        if query.contains("accountView(") {
            if self.refuses {
                return json!({"data": {"accountView": null}, "errors": [{"message": "permission denied"}]})
                    .to_string();
            }
            let view = self.view(&quoted("accountView(user: \"").expect("a user"));
            let offers: Vec<Value> = view
                .offers
                .iter()
                .map(|(nft, (creditor, debitor))| {
                    json!({"nftId": nft, "creditor": name(*creditor), "debitor": name(*debitor)})
                })
                .collect();
            return json!({"data": {"accountView": {
                "owned": view.owned.iter().collect::<Vec<_>>(),
                "offers": offers,
                "autoAccept": view.auto_accept,
            }}})
            .to_string();
        }
        if query.contains("nfts(") {
            let user = number(&quoted("nfts(user: \"").expect("a user"));
            let first: usize = query[query.find("first: ").unwrap() + 7..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .unwrap();
            // (A cursor is the row's place, in hex.)
            let from = quoted("after: \"").map_or(0, |c| usize::from_str_radix(&c, 16).unwrap());
            let rows = self.owned(user);
            let page: Vec<Value> = rows
                .iter()
                .skip(from)
                .take(first)
                .map(|(nft, issuer)| json!({"node": {"id": nft, "issuer": name(*issuer)}}))
                .collect();
            let end = from + page.len();
            return json!({"data": {"nfts": {
                "edges": page,
                "pageInfo": {"hasNextPage": end < rows.len(), "endCursor": format!("{end:08x}")},
            }}})
            .to_string();
        }
        if query.contains("nftDetails(") {
            let mut data = serde_json::Map::new();
            for (at, _) in query.match_indices("nftDetails(nftId: ") {
                let nft: u32 = query[at + 18..]
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect::<String>()
                    .parse()
                    .unwrap();
                // (Under the name the query gives it, or its own.)
                let before = query[..at].trim_end().rsplit(' ').next().unwrap();
                let key = before.strip_suffix(':').unwrap_or("nftDetails");
                data.insert(
                    key.to_string(),
                    match self.nfts.get(&nft) {
                        Some((issuer, owner)) => json!({
                            "issuer": {"account": name(*issuer)},
                            "owner": {"account": name(*owner)},
                        }),
                        None => Value::Null,
                    },
                );
            }
            return json!({ "data": data }).to_string();
        }
        panic!("the plugin asked {query}");
    }
}

#[derive(Default)]
pub struct Host {
    pub node: Node,
    /// The queries the plugin had the host read of the node (a
    /// subscription's query is not among them: see `subscribed`).
    pub reads: Vec<String>,
    /// Reads of the node are not answered until `answer_reads`.
    pub hold_reads: bool,
    /// The client cannot say the block of anything: it has no `read`, only
    /// the plain `query`, and an applied transaction comes without its block.
    pub no_stamps: bool,
    held_reads: Vec<(u64, String, bool)>,
    /// Every transaction the plugin had the host submit (answered or held).
    pub submitted: Vec<Vec<Action>>,
    /// Transactions are not answered until `applied` or `refused`.
    pub hold_transactions: bool,
    held: Vec<u64>,
    /// What the plugin told its views (an event of the plugin's), by name:
    /// it has none, and nothing is ever here.
    pub events: Vec<String>,
    /// What the plugin added to a transaction another plugin opened: the
    /// transaction's handle and the actions.
    pub added: Vec<(u64, Vec<Action>)>,
    /// Every other request to the host, by method.
    pub other: Vec<String>,
    /// How often the plugin asked the host for a pause.
    pub pauses: usize,
    /// Every subscription the plugin made, by request, in order.
    pub subscriptions: Vec<u64>,
    /// The query of each.
    pub subscribed: Vec<String>,
    /// A subscription is not answered when it is made: the test says how
    /// it goes (`answer_subscription`, `block`, `end_subscription`).
    /// Otherwise the node answers it at once and its next block follows:
    /// the plugin is sent the service's events from then on.
    pub hold_subscriptions: bool,
    /// The replies that came, by the request they answer.
    replies: BTreeMap<u64, Envelope>,
    /// The items of the streams that are open, by request.
    items: BTreeMap<u64, Vec<Live>>,
    next: u64,
}

impl Host {
    pub fn start() -> Host {
        Host::start_as("alice")
    }

    pub fn start_as(user: &str) -> Host {
        broker::reset();
        let mut host = Host {
            node: Node {
                block: 40,
                most: 1000,
                ..Node::default()
            },
            next: 10,
            ..Host::default()
        };
        broker::login(plugin, user, "nft", "c0ffee");
        host.serve();
        host
    }

    fn stamp(&self) -> Option<Stamp> {
        if self.no_stamps {
            return None;
        }
        Some(Stamp {
            number: self.node.block,
            id: "ab".repeat(32),
        })
    }

    /// The reply to a read of `query`: with the block it was read at
    /// (`read`), or without (`query`).
    fn read(&mut self, query: String, stamped: bool) -> Vec<u8> {
        let answer = self.node.answer(&query).into_bytes();
        self.reads.push(query);
        if stamped {
            psio::to_pssz(&Stamped {
                body: answer,
                block: self.stamp(),
            })
        } else {
            psio::to_pssz(&answer)
        }
    }

    /// Answers what the plugin asks of the host until nothing more comes.
    pub fn serve(&mut self) {
        for _ in 0..500 {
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
                if envelope.to == VIEWS {
                    self.events.push(envelope.method.clone());
                }
                if envelope.to != HOST || envelope.request == 0 {
                    continue;
                }
                let body = match envelope.method.as_str() {
                    "read" | "query" => {
                        let stamped = envelope.method == "read";
                        let request = if stamped {
                            psio::from_pssz::<args::read>(&envelope.body)
                                .unwrap()
                                .request
                        } else {
                            psio::from_pssz::<args::query>(&envelope.body)
                                .unwrap()
                                .request
                        };
                        let query = String::from_utf8(request.body).unwrap();
                        if stamped && self.no_stamps {
                            broker::reply(
                                plugin,
                                envelope.request,
                                ERROR,
                                psio::to_pssz(&"no such method: read".to_string()),
                            );
                            continue;
                        }
                        if self.hold_reads {
                            self.held_reads.push((envelope.request, query, stamped));
                            continue;
                        }
                        self.read(query, stamped)
                    }
                    "submit" => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push(a.actions);
                        self.held.push(envelope.request);
                        if self.hold_transactions {
                            continue;
                        }
                        self.node.block += 1;
                        self.applied();
                        continue;
                    }
                    "sleep" => {
                        self.pauses += 1;
                        continue;
                    }
                    "subscribe" => {
                        let a: args::subscribe = psio::from_pssz(&envelope.body).unwrap();
                        self.subscriptions.push(envelope.request);
                        self.subscribed
                            .push(String::from_utf8(a.request.body).unwrap());
                        if !self.hold_subscriptions {
                            self.follow_begins();
                        }
                        continue;
                    }
                    "tx_add" => {
                        let a: args::tx_add = psio::from_pssz(&envelope.body).unwrap();
                        self.added.push((a.handle, a.actions));
                        Vec::new()
                    }
                    other => {
                        self.other.push(other.to_string());
                        Vec::new()
                    }
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// The reads that were held are answered, with what the node has now.
    pub fn answer_reads(&mut self) {
        for (request, query, stamped) in std::mem::take(&mut self.held_reads) {
            let body = self.read(query, stamped);
            broker::reply(plugin, request, OK, body);
        }
        self.serve();
    }

    /// The reads that were held fail: the node could not be asked.
    pub fn fail_reads(&mut self) {
        for (request, _, _) in std::mem::take(&mut self.held_reads) {
            broker::reply(
                plugin,
                request,
                ERROR,
                psio::to_pssz(&"host: the node could not be reached".to_string()),
            );
        }
        self.serve();
    }

    /// The transactions that were held are applied, in the node's block.
    pub fn applied(&mut self) {
        for request in std::mem::take(&mut self.held) {
            let body = psio::to_pssz(&Applied {
                id: "cd".repeat(32),
                block: self.stamp(),
            });
            broker::reply(plugin, request, OK, body);
        }
        self.serve();
    }

    /// The transactions that were held are refused.
    pub fn refused(&mut self, why: &str) {
        for request in std::mem::take(&mut self.held) {
            broker::reply(plugin, request, ERROR, psio::to_pssz(&why.to_string()));
        }
        self.serve();
    }

    /// The node's next message on the plugin's newest subscription.
    pub fn update(&mut self, update: Update) {
        let request = *self.subscriptions.last().expect("a subscription");
        broker::reply(plugin, request, NEXT, psio::to_pssz(&update));
        self.serve();
    }

    /// The newest subscription's query is answered, at the node's block.
    pub fn answer_subscription(&mut self) {
        let query = self.subscribed.last().expect("a subscription").clone();
        self.update(Update {
            block: self.node.block,
            answer: Some(self.node.answer(&query).into_bytes()),
            events: vec![],
        });
    }

    /// The node's block, with these events of the service in it (or these
    /// of them: a block's events may come in more than one message), as a
    /// subscriber is sent them.
    pub fn block(&mut self, events: Vec<Vec<u8>>) {
        self.update(Update {
            block: self.node.block,
            answer: None,
            events,
        });
    }

    /// The newest subscription is answered and the node's next block
    /// follows it: the plugin is sent the service's events from now on.
    pub fn follow_begins(&mut self) {
        self.answer_subscription();
        self.node.block += 1;
        self.block(vec![]);
    }

    /// THE CHAIN MOVES ON by one block in which the service does `acts`:
    /// the plugin is sent the events of it. What the service emitted.
    pub fn chain(&mut self, acts: impl FnOnce(&mut Node) -> Vec<Event>) -> Vec<Event> {
        self.node.block += 1;
        let events = acts(&mut self.node);
        self.block(events.iter().map(sent).collect());
        events
    }

    /// The newest subscription ends, as the host says an end of `kind`.
    pub fn end_subscription(&mut self, kind: &str) {
        let request = *self.subscriptions.last().expect("a subscription");
        broker::reply(
            plugin,
            request,
            ERROR,
            psio::to_pssz(&psibase_client_plugin::failure(kind, "as the host says it")),
        );
        self.serve();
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
        self.serve();
        request
    }

    /// The reply to `request`, if it has come.
    pub fn reply(&mut self, request: u64) -> Option<Envelope> {
        self.replies.remove(&request)
    }

    /// A request and its reply, as a result: the answer's bytes, or the
    /// failure's words.
    pub fn call_on(
        &mut self,
        origin: &str,
        from: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        let request = self.send(origin, from, method, body);
        let reply = self.reply(request).expect("an answer");
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    /// A request of the nft app's own view. Its number.
    pub fn view(&mut self, method: &str, body: Vec<u8>) -> u64 {
        self.send("nft", VIEW, method, body)
    }

    /// Opens a live query. Its number: see `items`, `ended`, `withdraw`.
    pub fn open(&mut self, origin: &str, from: &str, query: Vec<u8>) -> u64 {
        self.send(origin, from, "live", psio::to_pssz(&(query,)))
    }

    /// The items the live query `request` was answered with since last asked.
    pub fn items(&mut self, request: u64) -> Vec<Live> {
        self.serve();
        self.items.remove(&request).unwrap_or_default()
    }

    /// The one item that came since last asked.
    pub fn item(&mut self, request: u64) -> Live {
        let mut items = self.items(request);
        assert_eq!(items.len(), 1, "one answer: {items:?}");
        items.remove(0)
    }

    /// The last of the items that came since last asked.
    pub fn last(&mut self, request: u64) -> Live {
        self.items(request).pop().expect("an answer")
    }

    /// Why the live query ended, if it has.
    pub fn ended(&mut self, request: u64) -> Option<String> {
        self.replies
            .get(&request)
            .map(|reply| psio::from_pssz::<String>(&reply.body).unwrap_or_default())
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
        self.serve();
    }
}

/// The node has: alice's own 3 and 5 (5 on offer to bob), 8 that carol
/// made and alice owns, 9 that bob made and offers to alice, 2 that is
/// carol's alone; alice's stored choice is false.
pub fn some_nfts(host: &mut Host) {
    let node = &mut host.node;
    node.mint(3, "alice");
    node.mint(5, "alice");
    node.credit(5, "bob");
    node.mint(8, "carol");
    node.credit(8, "alice");
    node.debit(8);
    node.mint(9, "bob");
    node.credit(9, "alice");
    node.mint(2, "carol");
    node.set_auto("alice", Some(false));
}

/// All of what the nft app's own view may select.
pub const MINE: &str = "{ mine { account owned { id issuer offeredTo } incoming { id issuer from to } outgoing { id issuer from to } autoAccept more } }";

/// WHAT THE SERVICE SAYS `user` HAS, as the plugin's `mine` words it: the
/// service's own picture of the account (`view`: its `accountView`, with
/// the service's own fold of the events after it), and who made each NFT
/// (`issuers`: the node's word; an NFT that is not in it has `""`).
pub fn mine(user: &str, view: &View, issuers: &BTreeMap<u32, (u64, u64)>, more: bool) -> Value {
    let issuer = |nft: &u32| issuers.get(nft).map(|(issuer, _)| name(*issuer));
    let offer = |(nft, (creditor, debitor)): (&u32, &(u64, u64))| json!({"id": nft, "issuer": issuer(nft).unwrap_or_default(), "from": name(*creditor), "to": name(*debitor)});
    let owned: Vec<Value> = view
        .owned
        .iter()
        .map(|nft| {
            let to = view.offers.get(nft).filter(|offer| offer.0 == view.me);
            json!({"id": nft, "issuer": issuer(nft).unwrap_or_default(), "offeredTo": to.map(|offer| name(offer.1)).unwrap_or_default()})
        })
        .collect();
    let incoming: Vec<Value> = view
        .offers
        .iter()
        .filter(|(_, offer)| offer.1 == view.me)
        .map(offer)
        .collect();
    let outgoing: Vec<Value> = view
        .offers
        .iter()
        .filter(|(_, offer)| offer.0 == view.me)
        .map(offer)
        .collect();
    json!({
        "account": user,
        "owned": owned,
        "incoming": incoming,
        "outgoing": outgoing,
        "autoAccept": view.auto_accept,
        "more": more,
    })
}

/// A query prepared against the schema the plugin publishes, as a view
/// has it when it is built; here, with the compiler at hand.
pub struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    pub fn new(text: &str) -> Prepared {
        let schema = psio::graphql::GqlSchema::from_bytes(nft_client_plugin::api::live::SCHEMA)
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

    /// The request's bytes (the query has no parameters).
    pub fn request(&self) -> Vec<u8> {
        let values = psio::graphql::variables_from_json("{}").unwrap();
        self.query.request(&self.schema, &values, None).unwrap()
    }

    /// What an answer says, as the GraphQL response it is.
    pub fn read(&self, answer: &[u8]) -> Value {
        serde_json::from_str(
            &self
                .query
                .response_json(&self.schema, None, answer)
                .unwrap(),
        )
        .unwrap()
    }
}
