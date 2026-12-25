//! The host the Profiles plugin's tests play: the plugin's persistent
//! tables, a node that answers what the plugin reads of the profiles
//! service, the subscription to the service's events, transactions, and
//! what the plugin sent to its views. No node and no broker.
#![allow(dead_code)]

use profiles_client_plugin::__dispatcher as plugin;
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK, VIEWS};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied, Update};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;
use std::collections::{BTreeMap, BTreeSet};

pub const VIEW: &str = "profiles/view";

/// The text the node keeps an account's rows under: the text of its
/// NUMBER. The service reads an account by its number, whichever of its
/// texts a query names it by (its name; `#` and 13 characters for an
/// account whose name does not fit the number), and says where a picture
/// is by the text of the number.
pub fn kept(account: &str) -> String {
    psibase::AccountNumber::from_exact(account)
        .map(|number| number.to_string())
        .unwrap_or_else(|_| account.to_string())
}

/// What the node has now, each account under the text of its number
/// ([`kept`]).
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
    /// THE DEVICE'S ROWS, where this host is one of several of the same
    /// user on one device (each frame of an app its own host): the
    /// plugin's tables are kept there, and `store` is not used.
    pub device: Option<std::sync::Arc<std::sync::Mutex<Store>>>,
    pub node: Node,
    /// The queries the plugin had the host read.
    pub reads: Vec<String>,
    /// Every transaction the plugin had the host submit (answered or held).
    pub submitted: Vec<Vec<Action>>,
    /// Reads of the node are not answered until `answer_reads`.
    pub hold_reads: bool,
    held_reads: Vec<(u64, String)>,
    /// Transactions are not answered until `applied` or `refused`.
    pub hold_transactions: bool,
    held: Vec<u64>,
    /// What the plugin told its views (an event of the plugin's), by name:
    /// it has none, and nothing is ever here.
    pub events: Vec<String>,
    /// The tables the plugin had the host read whole, in order.
    pub ranges: Vec<String>,
    /// The host does not answer a write of the plugin's tables until
    /// `release_writes`.
    pub hold_writes: bool,
    pub held_writes: Vec<Envelope>,
    /// The host does not answer a read of a whole table when it is asked:
    /// `release_ranges` answers it, with the rows AS THEY WERE WHEN IT WAS
    /// ASKED (a read that is under way while the rows change).
    pub hold_ranges: bool,
    held_ranges: Vec<(u64, Vec<u8>)>,
    /// What the user chooses in the host's chooser the next time it is
    /// shown: (name, bytes) of each file; none: nothing is chosen.
    pub chosen: Vec<(String, Vec<u8>)>,
    /// The choosers the plugin had the host show.
    pub choosers: Vec<psibase_client_plugin::host::PickOptions>,
    /// The parts of chosen files the plugin read: (handle, offset, length).
    pub file_reads: Vec<(u64, u64, u32)>,
    /// Every other request to the host, by method (`present`, `dismiss`).
    pub other: Vec<String>,
    /// How often the plugin asked the host for a pause.
    pub pauses: usize,
    /// Every subscription the plugin made, by request, in order.
    pub subscriptions: Vec<u64>,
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
        Host::start_with(user, None)
    }

    /// A host of `user` that keeps the plugin's tables in `device`, as
    /// every other host of that user on the device does.
    pub fn start_on(user: &str, device: std::sync::Arc<std::sync::Mutex<Store>>) -> Host {
        Host::start_with(user, Some(device))
    }

    fn start_with(user: &str, device: Option<std::sync::Arc<std::sync::Mutex<Store>>>) -> Host {
        broker::reset();
        let mut host = Host {
            node: Node {
                block: 40,
                ..Node::default()
            },
            next: 10,
            device,
            ..Host::default()
        };
        broker::login(plugin, user, "profiles", "c0ffee");
        host.serve();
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
        self.serve();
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
            let account = kept(&account);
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
                if self.hold_writes && envelope.method == "table_apply" {
                    self.held_writes.push(envelope);
                    continue;
                }
                let body = match envelope.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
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
                    "read" => {
                        let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body.clone()).unwrap();
                        if self.hold_reads {
                            self.held_reads.push((envelope.request, query));
                            continue;
                        }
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
                        self.pauses += 1;
                        continue;
                    }
                    "subscribe" => {
                        self.subscriptions.push(envelope.request);
                        if !self.hold_subscriptions {
                            let block = self.node.block;
                            for update in [
                                Update {
                                    block,
                                    answer: Some(br#"{"data":{"provider":""}}"#.to_vec()),
                                    events: vec![],
                                },
                                Update {
                                    block: block + 1,
                                    answer: None,
                                    events: vec![],
                                },
                            ] {
                                broker::reply(
                                    plugin,
                                    envelope.request,
                                    NEXT,
                                    psio::to_pssz(&update),
                                );
                            }
                        }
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

    /// The reads that were held are answered, with what the node has now.
    pub fn answer_reads(&mut self) {
        for (request, query) in std::mem::take(&mut self.held_reads) {
            let answer = self.answer(&query);
            self.reads.push(query);
            let body = psio::to_pssz(&Stamped {
                body: answer.into_bytes(),
                block: self.stamp(),
            });
            broker::reply(plugin, request, OK, body);
        }
        self.serve();
    }

    /// The host answers the writes it held (`hold_writes`), in order.
    pub fn release_writes(&mut self) {
        self.hold_writes = false;
        for envelope in std::mem::take(&mut self.held_writes) {
            let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
            let applied = self.rows(|rows| rows.apply(&a.writes));
            broker::reply(plugin, envelope.request, OK, psio::to_pssz(&applied));
        }
        self.serve();
    }

    /// The host answers the reads of whole tables it held (`hold_ranges`),
    /// in order, each with the rows as they were when it was asked.
    pub fn release_ranges(&mut self) {
        self.hold_ranges = false;
        for (request, rows) in std::mem::take(&mut self.held_ranges) {
            broker::reply(plugin, request, OK, rows);
        }
        self.serve();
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

    /// The node's next message on the plugin's newest subscription.
    pub fn update(&mut self, update: Update) {
        let request = *self.subscriptions.last().expect("a subscription");
        broker::reply(plugin, request, NEXT, psio::to_pssz(&update));
        self.serve();
    }

    /// The newest subscription's query is answered, at the node's block.
    pub fn answer_subscription(&mut self) {
        self.update(Update {
            block: self.node.block,
            answer: Some(br#"{"data":{"provider":""}}"#.to_vec()),
            events: vec![],
        });
    }

    /// The block `block`, with these events of the service in it, as a
    /// subscriber is sent it.
    pub fn block(&mut self, block: u32, events: Vec<Vec<u8>>) {
        self.update(Update {
            block,
            answer: None,
            events,
        });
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

    /// A page of Profiles' own view has the user's profile open: the
    /// service's events are followed from here on, and what is held of
    /// the user is answered from.
    pub fn follow_me(&mut self) -> u64 {
        let me = Prepared::new("{ me { displayName bio picture provider } }");
        let page = self.open("profiles", VIEW, me.request("{}"));
        self.items(page);
        page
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
            .insert(kept(account), (name.to_string(), bio.to_string()));
        self.node.block += 1;
    }

    /// How often the plugin had the host read `table` whole since last asked.
    pub fn ranged(&mut self, table: &str) -> usize {
        let count = self.ranges.iter().filter(|t| *t == table).count();
        self.ranges.retain(|t| t != table);
        count
    }
}

/// The profiles service's event that `account` changed these parts of its
/// profile, as the node sends a subscriber an event of `service`.
pub fn changed_by(
    service: &str,
    account: &str,
    words: Option<(&str, &str)>,
    picture: Option<bool>,
    provider: Option<&str>,
) -> Vec<u8> {
    use psibase::{AccountNumber, UiEvents};
    let event = profiles_core::ui::ProfilesUi::Changed {
        account: AccountNumber::from_exact(account).unwrap(),
        display_name: words.map(|w| psio::pssz::BoundedString(w.0.to_string())),
        bio: words.map(|w| psio::pssz::BoundedString(w.1.to_string())),
        picture,
        provider: provider.map(|p| psio::pssz::BoundedString(p.to_string())),
    };
    let bit = event.ui_event_bit();
    // (The node writes the emitting service and the kind into the body.)
    let mut body = Vec::new();
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(
        &AccountNumber::from_exact(service)
            .unwrap()
            .value
            .to_le_bytes(),
    );
    body.extend_from_slice(&((1u64 << 56) | (1u64 << bit)).to_le_bytes());
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&event.into_data());
    body
}

/// The same, of the profiles service.
pub fn changed(
    account: &str,
    words: Option<(&str, &str)>,
    picture: Option<bool>,
    provider: Option<&str>,
) -> Vec<u8> {
    changed_by("profiles", account, words, picture, provider)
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
