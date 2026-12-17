//! The host the Profiles plugin's tests play: the plugin's persistent
//! tables, a node that answers what the plugin reads of the profiles
//! service, transactions, pauses, and what the plugin sent to its views.
//! No node and no broker.
#![allow(dead_code)]

use profiles_client_plugin::__dispatcher as plugin;
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK, VIEWS};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;
use std::collections::{BTreeMap, BTreeSet};

pub const VIEW: &str = "profiles/view";

/// What the node has now.
#[derive(Default)]
pub struct Node {
    /// account -> (display name, bio).
    pub profiles: BTreeMap<String, (String, String)>,
    /// The accounts that have a picture.
    pub pictures: BTreeSet<String>,
    /// account -> its preferred provider.
    pub providers: BTreeMap<String, String>,
    pub block: u32,
}

#[derive(Default)]
pub struct Host {
    pub store: Store,
    pub node: Node,
    /// The queries the plugin had the host read.
    pub reads: Vec<String>,
    /// Every transaction the plugin had the host submit (answered or held).
    pub submitted: Vec<Vec<Action>>,
    /// Transactions are not answered until `applied` or `refused`.
    pub hold_transactions: bool,
    held: Vec<u64>,
    /// The events the plugin told its views, by name.
    pub events: Vec<String>,
    /// What the user chooses in the host's chooser the next time it is
    /// shown: (name, bytes) of each file; none: nothing is chosen.
    pub chosen: Vec<(String, Vec<u8>)>,
    /// The choosers the plugin had the host show.
    pub choosers: Vec<psibase_client_plugin::host::PickOptions>,
    /// The parts of chosen files the plugin read: (handle, offset, length).
    pub file_reads: Vec<(u64, u64, u32)>,
    /// Every other request to the host, by method (`present`, `dismiss`).
    pub other: Vec<String>,
    /// The pauses the plugin is in.
    sleeping: Vec<u64>,
    /// The replies that came, by the request they answer.
    replies: BTreeMap<u64, Envelope>,
    /// The items of the streams that are open, by request.
    items: BTreeMap<u64, Vec<Live>>,
    next: u64,
}

/// The fields of the query the plugin reads the node with: (alias, field, account).
fn fields(query: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for (at, _) in query.match_indices("(account: \"") {
        let before = &query[..at];
        let field = before.rsplit(' ').next().unwrap().to_string();
        let alias = before
            .trim_end_matches(field.as_str())
            .trim_end()
            .rsplit(' ')
            .next()
            .unwrap()
            .trim_end_matches(':')
            .to_string();
        let rest = &query[at + "(account: \"".len()..];
        let account = rest[..rest.find('"').unwrap()].to_string();
        out.push((alias, field, account));
    }
    out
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
                ..Node::default()
            },
            next: 10,
            ..Host::default()
        };
        broker::login(plugin, user, "profiles", "c0ffee");
        host.serve();
        host
    }

    fn stamp(&self) -> Option<Stamp> {
        Some(Stamp {
            number: self.node.block,
            id: "ab".repeat(32),
        })
    }

    fn answer(&self, query: &str) -> String {
        let mut data = serde_json::Map::new();
        for (alias, field, account) in fields(query) {
            let value = match field.as_str() {
                "profile" => match self.node.profiles.get(&account) {
                    Some((name, bio)) => serde_json::json!({"displayName": name, "bio": bio}),
                    None => serde_json::Value::Null,
                },
                // (As the service answers `avatar(account)`: the picture's path, or empty for none.)
                "avatar" => match self.node.pictures.contains(&account) {
                    true => format!("/avatar/{account}").into(),
                    false => "".into(),
                },
                "provider" => self
                    .node
                    .providers
                    .get(&account)
                    .cloned()
                    .unwrap_or_default()
                    .into(),
                other => panic!("the plugin read the field {other}"),
            };
            data.insert(alias, value);
        }
        serde_json::json!({ "data": data }).to_string()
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
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.get(&a.table, &a.key))
                    }
                    "table_range" => {
                        let a: args::table_range = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.range(&a.table, &a.page).unwrap())
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.apply(&a.writes))
                    }
                    "read" => {
                        let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body.clone()).unwrap();
                        let answer = self.answer(&query);
                        self.reads.push(query);
                        psio::to_pssz(&Stamped {
                            body: answer.into_bytes(),
                            block: self.stamp(),
                        })
                    }
                    "submit" => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push(a.actions);
                        if self.hold_transactions {
                            self.held.push(envelope.request);
                            continue;
                        }
                        self.node.block += 1;
                        psio::to_pssz(&Applied {
                            id: "cd".repeat(32),
                            block: self.stamp(),
                        })
                    }
                    "pick_files" => {
                        let a: args::pick_files = psio::from_pssz(&envelope.body).unwrap();
                        self.choosers.push(a.options);
                        let picked: Vec<psibase_client_plugin::host::Picked> = self
                            .chosen
                            .iter()
                            .enumerate()
                            .map(|(i, (name, bytes))| psibase_client_plugin::host::Picked {
                                handle: 100 + i as u64,
                                name: name.clone(),
                                path: name.clone(),
                                size: bytes.len() as u64,
                            })
                            .collect();
                        psio::to_pssz(&picked)
                    }
                    "read_file" => {
                        let a: args::read_file = psio::from_pssz(&envelope.body).unwrap();
                        self.file_reads.push((a.handle, a.offset, a.length));
                        let bytes = &self.chosen[(a.handle - 100) as usize].1;
                        let from = (a.offset as usize).min(bytes.len());
                        let to = (from + a.length as usize).min(bytes.len());
                        psio::to_pssz(&bytes[from..to].to_vec())
                    }
                    "sleep" => {
                        self.sleeping.push(envelope.request);
                        continue;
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

    /// The transactions that were held are applied, in the node's next block.
    pub fn applied(&mut self) {
        for request in std::mem::take(&mut self.held) {
            self.node.block += 1;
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

    /// The pauses the plugin is in are over.
    pub fn wake(&mut self) -> usize {
        let sleeping = std::mem::take(&mut self.sleeping);
        for request in &sleeping {
            broker::reply(plugin, *request, OK, Vec::new());
        }
        self.serve();
        sleeping.len()
    }

    pub fn pauses(&self) -> usize {
        self.sleeping.len()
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

    /// A request and its reply.
    pub fn ask(&mut self, origin: &str, from: &str, method: &str, body: Vec<u8>) -> Envelope {
        let request = self.send(origin, from, method, body);
        self.reply(request).expect("an answer")
    }

    /// The same, as a result: the answer's bytes, or the failure's words.
    pub fn call_on(
        &mut self,
        origin: &str,
        from: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        let reply = self.ask(origin, from, method, body);
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    /// A request of Profiles' own view.
    pub fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_on("profiles", VIEW, method, body)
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

    /// The node has this profile from now on (saved elsewhere: the plugin is not told).
    pub fn node_has(&mut self, account: &str, name: &str, bio: &str) {
        self.node
            .profiles
            .insert(account.to_string(), (name.to_string(), bio.to_string()));
        self.node.block += 1;
    }

    /// How often the views were told `event` since last asked.
    pub fn told(&mut self, event: &str) -> usize {
        let count = self.events.iter().filter(|e| *e == event).count();
        self.events.retain(|e| e != event);
        count
    }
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
            psio::graphql::GqlSchema::from_bytes(profiles_client_plugin::api::live::SCHEMA)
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
