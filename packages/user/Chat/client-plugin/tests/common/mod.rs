//! Chat's plugin against a played host and a played chain: no node and no
//! broker.
//!
//! THE CHAIN ([`Chain`]) does what the service `chat` does with `setKeys`,
//! `send` and `ack` (the same bounds, the same refusals, the same events to
//! the same readers), and answers the three queries the plugin makes as its
//! host would (GraphQL text in, the JSON of a GraphQL answer out). That
//! the REAL service answers these texts in this shape is a chain test
//! (`service/src/tests.rs`).
//!
//! A DEVICE ([`Peer`]) is one instance of the plugin with a host of its own
//! ([`Host`]: the persistent tables, the subscription, the transactions it
//! signs, the other apps' plugins). The runtime keeps an instance in
//! thread-local state, so each device is a thread, and a test tells it what
//! to do ([`Peer::on`]). A host signs a transaction only for a call of its
//! page, as the real ones do: one that the plugin starts by itself is
//! refused, in the real host's words.

#![allow(dead_code, unused_imports)]

use chat_client_plugin::__dispatcher as plugin;
pub use chat_client_plugin::api::{
    AttachmentLine, ConvInfo, ConvLine, Member, MessageLine, OutAttachment, Person, Reaction,
    Status,
};
use chat_wire::events::{self, Event};
use chat_wire::limits::*;
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK, VIEWS};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied, Update};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use psibase_client_plugin::{Connection, Page};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

pub const VIEW: &str = "chat/view";
/// The network's id, in hex, as a host gives it at login.
pub const CHAIN_ID: &str = "c0ffee";

pub fn account(name: &str) -> u64 {
    psibase::AccountNumber::from_exact(name).unwrap().value
}

pub fn name(account: u64) -> String {
    psibase::AccountNumber::new(account).to_string()
}

/// An account's chat seed in these tests.
pub fn seed(user: &str) -> Vec<u8> {
    let mut seed = vec![7u8; 32];
    seed[..user.len()].copy_from_slice(user.as_bytes());
    seed
}

// ------------------------------------------------------------- the chain

#[derive(Debug, Clone)]
pub struct Mail {
    pub id: u64,
    pub from: u64,
    pub to: Vec<u64>,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct Chain {
    /// account -> (version, enc, sign)
    pub keys: BTreeMap<u64, (u32, Vec<u8>, Vec<u8>)>,
    /// The accounts of the network that have set no chat key (one that has, exists).
    pub accounts: std::collections::BTreeSet<u64>,
    /// The Accounts rows: an account's number and the spelling it was registered under.
    pub spellings: BTreeMap<u64, String>,
    pub mails: BTreeMap<u64, Mail>,
    pub last: u64,
    /// The live events, in order: who may read (none: everybody), the body a subscriber is sent.
    pub events: Vec<(Option<Vec<u64>>, Vec<u8>)>,
    /// The transactions that were applied: who signed, the actions' names.
    pub applied: Vec<(String, Vec<String>)>,
    /// The transactions the chain refused: who signed, why.
    pub refused: Vec<(String, String)>,
    /// The next transaction is refused with these words.
    pub refuse_next: Option<String>,
    /// The queries asked, by whom.
    pub queries: Vec<(String, String)>,
}

pub type Shared = Arc<Mutex<Chain>>;

/// A body as a subscriber is sent it: the emitting service, the event, its data.
fn body_of(event: &Event) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&account("chat").to_le_bytes());
    body.extend_from_slice(&(1u64 << event.index()).to_le_bytes());
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&event.data());
    body
}

impl Chain {
    fn emit(&mut self, readers: Option<Vec<u64>>, event: Event) {
        self.events.push((readers, body_of(&event)));
    }

    /// A key change said to everybody, whatever the table holds: what a node that lies would send.
    pub fn say_keys(&mut self, who: &str, version: u32, enc: Vec<u8>, sign: Vec<u8>) {
        self.emit(
            None,
            Event::KeysChanged(events::KeysChanged {
                account: account(who),
                version,
                enc_key: enc,
                sign_key: sign,
            }),
        );
    }

    /// `send`, as the service does it.
    pub fn send(&mut self, from: u64, to: Vec<u64>, body: Vec<u8>) -> Result<u64, String> {
        if to.is_empty() || to.len() > MAX_RECIPIENTS {
            return Err("a mail has 1 to 32 recipients".into());
        }
        if body.is_empty() || body.len() > MAX_BODY {
            return Err("a body is 1 to 16384 bytes".into());
        }
        if to
            .iter()
            .enumerate()
            .any(|(at, account)| to[..at].contains(account))
        {
            return Err("a recipient is named once".into());
        }
        if !self.keys.contains_key(&from) {
            return Err("sender has no chat key".into());
        }
        if to.iter().any(|account| !self.keys.contains_key(account)) {
            return Err("recipient has no chat key".into());
        }
        self.last += 1;
        let id = self.last;
        let inline = if body.len() <= EVENT_INLINE_BODY {
            body.clone()
        } else {
            Vec::new()
        };
        self.emit(
            Some(to.clone()),
            Event::Mail(events::Mail {
                id,
                from,
                sent: 1,
                expires: 1 + DEFAULT_TTL,
                size: body.len() as u32,
                body: inline,
            }),
        );
        self.mails.insert(id, Mail { id, from, to, body });
        Ok(id)
    }

    fn act(&mut self, sender: u64, action: &Action) -> Result<(), String> {
        match action.method.as_str() {
            "setKeys" => {
                let (expect, enc, sign): (u32, Vec<u8>, Vec<u8>) =
                    psio::from_pssz(&action.data).map_err(|e| e.to_string())?;
                let version = self.keys.get(&sender).map_or(0, |row| row.0);
                if version != expect {
                    return Err("the keys are not at the version expected".into());
                }
                self.keys
                    .insert(sender, (version + 1, enc.clone(), sign.clone()));
                self.emit(
                    None,
                    Event::KeysChanged(events::KeysChanged {
                        account: sender,
                        version: version + 1,
                        enc_key: enc,
                        sign_key: sign,
                    }),
                );
                Ok(())
            }
            "send" => {
                let (to, ttl, body): (Vec<u64>, u32, Vec<u8>) =
                    psio::from_pssz(&action.data).map_err(|e| e.to_string())?;
                assert_eq!(
                    ttl, 0,
                    "the plugin leaves the time to the service's default"
                );
                self.send(sender, to, body).map(|_| ())
            }
            "ack" => {
                let (ids,): (Vec<u64>,) =
                    psio::from_pssz(&action.data).map_err(|e| e.to_string())?;
                if ids.is_empty() || ids.len() > MAX_ACK {
                    return Err("1 to 64 mails are acknowledged at a time".into());
                }
                for id in &ids {
                    let Some(mail) = self.mails.get_mut(id) else {
                        return Err("no such mail".into());
                    };
                    let Some(at) = mail.to.iter().position(|to| *to == sender) else {
                        return Err("not addressed to you".into());
                    };
                    mail.to.remove(at);
                    if mail.to.is_empty() {
                        self.mails.remove(id);
                    }
                }
                self.emit(
                    Some(vec![sender]),
                    Event::Acked(events::Acked {
                        account: sender,
                        ids,
                    }),
                );
                Ok(())
            }
            "signal" => {
                let (to, data): (Vec<u64>, Vec<u8>) =
                    psio::from_pssz(&action.data).map_err(|e| e.to_string())?;
                if to.is_empty() || to.len() > MAX_SIGNAL_READERS {
                    return Err("a signal has 1 to 64 readers".into());
                }
                if data.is_empty() || data.len() > MAX_SIGNAL {
                    return Err("a signal is 1 to 1900 bytes".into());
                }
                if !self.keys.contains_key(&sender) {
                    return Err("sender has no chat key".into());
                }
                self.emit(
                    Some(to),
                    Event::Signal(events::Signal { from: sender, data }),
                );
                Ok(())
            }
            other => Err(format!("no such action: {other}")),
        }
    }

    /// One transaction: all of its actions, or none.
    pub fn apply(&mut self, sender: &str, actions: &[Action]) -> Result<(), String> {
        let methods: Vec<String> = actions.iter().map(|action| action.method.clone()).collect();
        if let Some(why) = self.refuse_next.take() {
            self.refused.push((sender.to_string(), why.clone()));
            return Err(why);
        }
        let before = self.clone();
        for action in actions {
            if let Err(why) = self.act(account(sender), action) {
                let (mut refused, queries) = (
                    std::mem::take(&mut self.refused),
                    std::mem::take(&mut self.queries),
                );
                *self = before;
                refused.push((sender.to_string(), why.clone()));
                (self.refused, self.queries) = (refused, queries);
                return Err(why);
            }
        }
        self.applied.push((sender.to_string(), methods));
        Ok(())
    }

    pub fn inbox(&self, user: &str) -> Vec<u64> {
        let user = account(user);
        self.mails
            .values()
            .filter(|mail| mail.to.contains(&user))
            .map(|mail| mail.id)
            .collect()
    }

    /// The transactions `user` signed that were applied: each one's actions.
    pub fn applied_by(&self, user: &str) -> Vec<Vec<String>> {
        self.applied
            .iter()
            .filter(|(sender, _)| sender == user)
            .map(|(_, methods)| methods.clone())
            .collect()
    }

    fn quoted(text: &str, after: &str) -> Option<String> {
        let rest = &text[text.find(after)? + after.len()..];
        Some(rest[..rest.find('"')?].to_string())
    }

    /// A query of the plugin's, as its host answers it: the JSON of a GraphQL answer.
    pub fn answer(&mut self, user: &str, query: &str) -> String {
        self.queries.push((user.to_string(), query.to_string()));
        let mail_json = |mail: &Mail, body: bool| {
            let body = if body {
                format!(",\"body\":\"{}\"", psio::hex::to_hex_lower(&mail.body))
            } else {
                String::new()
            };
            format!(
                "{{\"id\":{},\"from\":\"{}\",\"sent\":1,\"expires\":{},\"size\":{}{body}}}",
                mail.id,
                name(mail.from),
                1 + DEFAULT_TTL,
                mail.body.len()
            )
        };
        if let Some(at) = query.find("keysOf(accounts: [") {
            let list = &query[at + 18..];
            let list = &list[..list.find(']').unwrap()];
            let rows: Vec<String> = list
                .split(',')
                .map(|name| name.trim().trim_matches('"'))
                .filter(|name| !name.is_empty())
                .map(|name| match self.keys.get(&account(name)) {
                    Some((version, enc, sign)) => {
                        format!("{{\"account\":\"{name}\",\"version\":{version},\"encKey\":\"{}\",\"signKey\":\"{}\"}}", psio::hex::to_hex_lower(enc), psio::hex::to_hex_lower(sign))
                    }
                    None => "null".to_string(),
                })
                .collect();
            assert!(rows.len() <= MAX_RECIPIENTS, "at most 32 accounts");
            return format!("{{\"data\":{{\"keysOf\":[{}]}}}}", rows.join(","));
        }
        if let Some(at) = query.find("accountsOf(accounts: [") {
            let list = &query[at + 22..];
            let list = &list[..list.find(']').unwrap()];
            let rows: Vec<String> = list
                .split(',')
                .map(|name| name.trim().trim_matches('"'))
                .filter(|name| !name.is_empty())
                .map(|name| {
                    let keys = match self.keys.get(&account(name)) {
                        Some((version, enc, sign)) => {
                            format!("{{\"account\":\"{name}\",\"version\":{version},\"encKey\":\"{}\",\"signKey\":\"{}\"}}", psio::hex::to_hex_lower(enc), psio::hex::to_hex_lower(sign))
                        }
                        None => "null".to_string(),
                    };
                    let exists = self.keys.contains_key(&account(name)) || self.accounts.contains(&account(name));
                    format!("{{\"account\":\"{name}\",\"exists\":{exists},\"keys\":{keys}}}")
                })
                .collect();
            assert!(rows.len() <= MAX_RECIPIENTS, "at most 32 accounts");
            return format!("{{\"data\":{{\"accountsOf\":[{}]}}}}", rows.join(","));
        }
        if query.contains("inbox(user: ") {
            let asked = Self::quoted(query, "inbox(user: \"").unwrap();
            if asked != user {
                return "{\"data\":{\"inbox\":null},\"errors\":[{\"message\":\"permission denied\"}]}".to_string();
            }
            let after = Self::quoted(query, "after: \"")
                .map_or(0, |cursor| u64::from_str_radix(&cursor, 16).unwrap());
            let mine: Vec<&Mail> = self
                .mails
                .values()
                .filter(|mail| mail.id > after && mail.to.contains(&account(user)))
                .collect();
            let page: Vec<&Mail> = mine.iter().copied().take(50).collect();
            let edges: Vec<String> = page
                .iter()
                .map(|mail| {
                    format!("{{\"node\":{}}}", mail_json(mail, query.contains(" body"))).to_string()
                })
                .collect();
            let end = page
                .last()
                .map_or("null".to_string(), |mail| format!("\"{:016x}\"", mail.id));
            return format!("{{\"data\":{{\"inbox\":{{\"edges\":[{}],\"pageInfo\":{{\"hasNextPage\":{},\"endCursor\":{end}}}}}}}}}", edges.join(","), mine.len() > page.len());
        }
        if query.contains("mail(user: ") {
            let id: u64 = query[query.find("id: ").unwrap() + 4..]
                .split(')')
                .next()
                .unwrap()
                .parse()
                .unwrap();
            let found = self
                .mails
                .get(&id)
                .filter(|mail| mail.to.contains(&account(user)));
            return format!(
                "{{\"data\":{{\"mail\":{}}}}}",
                found.map_or("null".to_string(), |mail| mail_json(mail, true))
            );
        }
        if query.contains("headBlock") {
            return "{\"data\":{\"headBlock\":1}}".to_string();
        }
        panic!("the plugin asked its service: {query}");
    }
}

// --------------------------------------------------------------- the host

pub struct Host {
    pub user: String,
    pub chain: Shared,
    pub store: Store,
    /// The subscription's request, and how many of the chain's events it has been sent.
    subscription: Option<u64>,
    sent_events: usize,
    /// This many mail events are sent AFTER the others of the next delivery.
    pub delay_mails: usize,
    /// The events the plugin told its views: (name, packed arguments).
    pub events: Vec<(String, Vec<u8>)>,
    /// `sync_wanted` was said and the page has not called `sync` since.
    sync_wanted: bool,
    /// Transactions are held (not answered) until `release`.
    pub park: bool,
    parked: Vec<(u64, Vec<Action>)>,
    /// The next transaction is not answered by the node, and the host says so (not the chain's no).
    pub no_reply_next: bool,
    /// Every row the plugin asked this device's store for, in order: (table, key).
    pub reads: Vec<(String, Vec<u8>)>,
    /// The call of the page that is being served; 0: none.
    serving: u64,
    /// What Contacts' plugin resolves: text -> account. None: the user has not let Chat look names up
    /// (`resolve_allowed` says no, and `resolve` is refused: Contacts puts its question to the user).
    pub contacts: Option<BTreeMap<String, String>>,
    /// How often Contacts' plugin was asked to resolve a name (each one where it is not allowed is a question).
    pub contacts_asked: usize,
    /// What Profiles' plugin says: account -> display name. None: it refuses.
    pub profiles: Option<BTreeMap<String, String>>,
    /// How often Profiles' plugin was asked (each one where it is not allowed is a question).
    pub profiles_asked: usize,
    /// The account's files of this app.
    pub files: BTreeMap<String, Vec<u8>>,
    next: u64,
    /// TIMERS: a sleep of [`TIMER_MS`] or more is not answered at once (as the short pauses are, which
    /// only move the clock): it is answered when this device's clock has passed it (`wait`, or the
    /// time other things took). (When it is due, the request.)
    sleepers: Vec<(u64, u64)>,
    /// How many of `events` a test has taken (`take_events`).
    taken: usize,
    /// THE LIVE QUERIES that are open (`open`), the items each was answered with and not yet taken
    /// (`items`), and why one ended.
    streams: BTreeSet<u64>,
    items: BTreeMap<u64, Vec<Live>>,
    pub ended: BTreeMap<u64, String>,
    /// The node does not answer a subscription (it has no room): see `drop_subscription`.
    hold_subscription: bool,
    /// Every query the plugin asked the node, in order, answered or not.
    pub node_queries: Vec<String>,
    /// The node is slow: a query is not answered until `answer_queries` (or `fail_queries`).
    pub hold_queries: bool,
    held_queries: Vec<(u64, String)>,
    /// The calls of the page begun with `ask` that are not answered yet, and the answers that came.
    asked: BTreeSet<u64>,
    answers: BTreeMap<u64, Result<Vec<u8>, String>>,
    /// THE HOST'S ANSWERS ABOUT NAMES (`account_names`, `account_of`), as every host makes them
    /// (`psibase_client_plugin::names`), from the chain's Accounts rows (`Chain::spellings`). A test may
    /// have the node say something else of a number (`names.node_says`).
    pub names: psibase_client_plugin::names::testing::Played,
    /// Every `account_names` the plugin asked the host: the numbers, in order.
    pub name_calls: Vec<Vec<u64>>,
    /// The host fails `account_names` with these words (a host without the call).
    pub names_fail: Option<String>,
    /// What THIS HOST answers for a number in place of what its directory says (a host that does not
    /// hold a name to its number: no host of the tree, and a plugin takes no host's word for it).
    pub names_say: BTreeMap<u64, String>,
    /// This host answers `account_names` with one name fewer than it was asked.
    pub names_short: bool,
    /// THIS ACCOUNT SIGNS IN while the plugin waits for the next row it asked the store for (the
    /// host's `login` comes before that row).
    pub sign_in_at_read: Option<String>,
}

/// What the host says where the node did not answer a query.
pub const NO_ANSWER: &str = "host: the node did not answer";

/// A sleep this long is a timer.
pub const TIMER_MS: u64 = 5_000;

impl Host {
    /// The plugin as new, over what the host kept.
    pub fn start(user: &str, chain: Shared, store: Store) -> Host {
        broker::reset();
        broker::set_now(1_700_000_000_000);
        let sent_events = chain.lock().unwrap().events.len();
        let mut host = Host {
            user: user.to_string(),
            chain,
            store,
            subscription: None,
            sent_events,
            delay_mails: 0,
            events: Vec::new(),
            sync_wanted: false,
            park: false,
            parked: Vec::new(),
            no_reply_next: false,
            reads: Vec::new(),
            serving: 0,
            contacts: Some(BTreeMap::new()),
            contacts_asked: 0,
            profiles: Some(BTreeMap::new()),
            profiles_asked: 0,
            files: BTreeMap::new(),
            next: 10,
            sleepers: Vec::new(),
            taken: 0,
            streams: BTreeSet::new(),
            items: BTreeMap::new(),
            ended: BTreeMap::new(),
            hold_subscription: false,
            node_queries: Vec::new(),
            hold_queries: false,
            held_queries: Vec::new(),
            asked: BTreeSet::new(),
            answers: BTreeMap::new(),
            names: psibase_client_plugin::names::testing::Played::new(),
            name_calls: Vec::new(),
            names_fail: None,
            names_say: BTreeMap::new(),
            names_short: false,
            sign_in_at_read: None,
        };
        broker::login(plugin, user, "chat", CHAIN_ID);
        host.serve(None);
        host
    }

    /// Another account is signed in to this instance: the broker's `login` again, to a module that
    /// holds what the account before it opened. (No host does so today: one user per instance.)
    pub fn sign_in(&mut self, user: &str) {
        self.user = user.to_string();
        broker::login(plugin, user, "chat", CHAIN_ID);
        self.serve(None);
    }

    fn submit(&mut self, request: u64, actions: Vec<Action>) {
        // A transaction is signed only for a call of the page (`pageThatAsked`, Supervisor/ui/src/host/host.ts).
        if self.serving == 0 {
            let words = "host: no page asked for this transaction".to_string();
            self.chain
                .lock()
                .unwrap()
                .refused
                .push((self.user.clone(), words.clone()));
            return broker::reply(plugin, request, ERROR, psio::to_pssz(&words));
        }
        if std::mem::take(&mut self.no_reply_next) {
            let words = "host: the node did not answer".to_string();
            return broker::reply(plugin, request, ERROR, psio::to_pssz(&words));
        }
        match self.chain.lock().unwrap().apply(&self.user, &actions) {
            Ok(()) => broker::reply(
                plugin,
                request,
                OK,
                psio::to_pssz(&Applied {
                    id: "00".to_string(),
                    block: None,
                }),
            ),
            Err(why) => broker::reply(
                plugin,
                request,
                ERROR,
                psio::to_pssz(&format!("chain: {why}")),
            ),
        }
    }

    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..200_000 {
            let out = broker::sent();
            if out.is_empty() {
                return reply;
            }
            for envelope in out {
                if let Some(stream) = envelope.in_reply_to.filter(|of| self.streams.contains(of)) {
                    if envelope.method == NEXT {
                        let item = psio::from_pssz::<Live>(&envelope.body).unwrap();
                        self.items.entry(stream).or_default().push(item);
                    } else {
                        let why = psio::from_pssz::<String>(&envelope.body).unwrap_or_default();
                        self.ended.insert(stream, why);
                    }
                    continue;
                }
                if let Some(call) = envelope.in_reply_to.filter(|of| self.asked.remove(of)) {
                    let answer = if envelope.method == OK {
                        Ok(envelope.body)
                    } else {
                        Err(psio::from_pssz::<String>(&envelope.body).unwrap())
                    };
                    self.answers.insert(call, answer);
                    continue;
                }
                if request.is_some() && envelope.in_reply_to == request {
                    reply = Some(envelope);
                    continue;
                }
                if envelope.to == VIEWS {
                    self.sync_wanted |= envelope.method == "sync_wanted";
                    self.events
                        .push((envelope.method.clone(), envelope.body.clone()));
                }
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let id = envelope.request;
                // Another app's plugin, through the broker.
                match envelope.to.as_str() {
                    "profiles" => {
                        assert_eq!(envelope.method, "profiles");
                        self.profiles_asked += 1;
                        let (accounts,): (Vec<String>,) = psio::from_pssz(&envelope.body).unwrap();
                        match &self.profiles {
                            Some(names) => {
                                let said: Vec<profiles_client_api::Profile> = accounts
                                    .iter()
                                    .map(|a| profiles_client_api::Profile { account: a.clone(), display_name: names.get(a).cloned().unwrap_or_default(), bio: String::new(), avatar: if names.contains_key(a) { format!("/avatar/{a}") } else { String::new() } })
                                    .collect();
                                broker::reply(plugin, id, OK, psio::to_pssz(&said));
                            }
                            None => broker::reply(plugin, id, ERROR, psio::to_pssz(&"needs-user: profiles chat-1: whether chat may read profiles is yours to decide, in profiles".to_string())),
                        }
                        continue;
                    }
                    "contacts" => {
                        if envelope.method == "resolve_allowed" {
                            broker::reply(plugin, id, OK, psio::to_pssz(&self.contacts.is_some()));
                            continue;
                        }
                        assert_eq!(envelope.method, "resolve");
                        self.contacts_asked += 1;
                        let (text,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                        match &self.contacts {
                            Some(book) => broker::reply(plugin, id, OK, psio::to_pssz(&book.get(&text).cloned())),
                            None => broker::reply(plugin, id, ERROR, psio::to_pssz(&"needs-user: contacts chat-1: whether chat may look up names is yours to decide, in contacts".to_string())),
                        }
                        continue;
                    }
                    "ipfs" => {
                        match envelope.method.as_str() {
                            "app_read" => {
                                let (path,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                                broker::reply(
                                    plugin,
                                    id,
                                    OK,
                                    psio::to_pssz(&self.files.get(&path).cloned()),
                                );
                            }
                            "app_write" => {
                                let (path, bytes): (String, Vec<u8>) =
                                    psio::from_pssz(&envelope.body).unwrap();
                                self.files.insert(path, bytes);
                                broker::reply(plugin, id, OK, Vec::new());
                            }
                            other => panic!("the plugin asked Files for {other}"),
                        }
                        continue;
                    }
                    _ => {}
                }
                assert_eq!(
                    envelope.to, HOST,
                    "the plugin sent a request to {}",
                    envelope.to
                );
                let body = match envelope.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        self.reads.push((a.table.clone(), a.key.clone()));
                        if let Some(other) = self.sign_in_at_read.take() {
                            self.user = other.clone();
                            broker::login(plugin, &other, "chat", CHAIN_ID);
                        }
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
                    "query" => {
                        let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body).unwrap();
                        self.node_queries.push(query.clone());
                        if self.hold_queries {
                            self.held_queries.push((id, query));
                            continue;
                        }
                        psio::to_pssz(
                            &self
                                .chain
                                .lock()
                                .unwrap()
                                .answer(&self.user, &query)
                                .into_bytes(),
                        )
                    }
                    "subscribe" => {
                        self.subscription = Some(id);
                        if self.hold_subscription {
                            continue;
                        }
                        broker::reply(
                            plugin,
                            id,
                            NEXT,
                            psio::to_pssz(&Update {
                                block: 1,
                                answer: Some(Vec::new()),
                                events: Vec::new(),
                            }),
                        );
                        continue;
                    }
                    "submit" => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        if self.park {
                            self.parked.push((id, a.actions));
                        } else {
                            self.submit(id, a.actions);
                        }
                        continue;
                    }
                    "sleep" => {
                        let a: args::sleep = psio::from_pssz(&envelope.body).unwrap();
                        if a.ms as u64 >= TIMER_MS {
                            self.sleepers
                                .push((psibase_client_plugin::now_ms() + a.ms as u64, id));
                            continue;
                        }
                        broker::advance(a.ms as u64);
                        Vec::new()
                    }
                    "account_names" | "account_of" => {
                        let mut numbers = Vec::new();
                        if envelope.method == "account_names" {
                            let a: args::account_names = psio::from_pssz(&envelope.body).unwrap();
                            numbers = a.numbers.clone();
                            self.name_calls.push(a.numbers);
                        }
                        let answer = match &self.names_fail {
                            Some(why) => Err(psibase_client_plugin::failure(
                                psibase_client_plugin::kind::HOST,
                                why,
                            )),
                            None => {
                                let spellings = self.chain.lock().unwrap().spellings.clone();
                                for spelling in spellings.values() {
                                    self.names.register(spelling);
                                }
                                self.names
                                    .host_call("chat", &envelope.method, &envelope.body)
                                    .unwrap()
                            }
                        };
                        match answer {
                            Ok(body) if envelope.method != "account_names" => body,
                            Ok(body) => {
                                let mut names: Vec<String> = psio::from_pssz(&body).unwrap();
                                for (number, name) in numbers.iter().zip(names.iter_mut()) {
                                    if let Some(said) = self.names_say.get(number) {
                                        *name = said.clone();
                                    }
                                }
                                if self.names_short {
                                    names.pop();
                                }
                                psio::to_pssz(&names)
                            }
                            Err(why) => {
                                broker::reply(plugin, id, ERROR, psio::to_pssz(&why));
                                continue;
                            }
                        }
                    }
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, id, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// A call of the app's own page begins: its number. With `park`, what is served stops at its transaction.
    pub fn begin(&mut self, method: &str, body: Vec<u8>) -> u64 {
        self.timers();
        self.next += 1;
        broker::advance(1);
        let request = self.next;
        self.serving = request;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: VIEW.to_string(),
                origin: Some("chat".to_string()),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        request
    }

    fn finish(&mut self, request: u64) -> Result<Vec<u8>, String> {
        let reply = self.serve(Some(request)).expect("an answer");
        self.serving = 0;
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    /// The transactions that were held are signed, and the call they belong to is served to its answer.
    pub fn release(&mut self, request: u64) -> Result<Vec<u8>, String> {
        self.park = false;
        self.serving = request;
        for (id, actions) in std::mem::take(&mut self.parked) {
            self.submit(id, actions);
        }
        self.finish(request)
    }

    /// A request of the app's own page: the packed result, or the failure's words.
    pub fn raw(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        let request = self.begin(method, body);
        self.finish(request)
    }

    /// A request of somebody else (`from` on a chain `origin`'s view started).
    pub fn raw_from(
        &mut self,
        origin: &str,
        from: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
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
        self.finish(request)
    }

    /// A call of the app's own page begins and is served as far as it goes without its answer being
    /// waited for: its number. Its answer, once it has come: `answer_of`.
    pub fn ask(&mut self, method: &str, body: Vec<u8>) -> u64 {
        let request = self.begin(method, body);
        self.asked.insert(request);
        self.serve(None);
        self.serving = 0;
        request
    }

    /// The answer of a call begun with `ask`, if it has come: its packed result, or its failure's words.
    pub fn answer_of(&mut self, request: u64) -> Option<Result<Vec<u8>, String>> {
        self.serve(None);
        self.answers.remove(&request)
    }

    /// The node answers the queries it held, and from now on each as it is asked.
    pub fn answer_queries(&mut self) {
        self.hold_queries = false;
        for (id, query) in std::mem::take(&mut self.held_queries) {
            let answer = self.chain.lock().unwrap().answer(&self.user, &query);
            broker::reply(plugin, id, OK, psio::to_pssz(&answer.into_bytes()));
        }
        self.serve(None);
    }

    /// The node answers none of the queries it held, and the host says so of each ([`NO_ANSWER`]);
    /// from now on each is answered as it is asked.
    pub fn fail_queries(&mut self) {
        self.hold_queries = false;
        for (id, _) in std::mem::take(&mut self.held_queries) {
            broker::reply(plugin, id, ERROR, psio::to_pssz(&NO_ANSWER.to_string()));
        }
        self.serve(None);
    }

    /// A LIVE QUERY of `from` (on a chain of requests `origin`'s view started) is opened: its number.
    pub fn open(&mut self, origin: &str, from: &str, query: Vec<u8>) -> u64 {
        self.next += 1;
        let request = self.next;
        self.streams.insert(request);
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
        self.serve(None);
        request
    }

    /// The items the live query `request` was answered with since this was last asked.
    pub fn items(&mut self, request: u64) -> Vec<Live> {
        self.serve(None);
        self.items.remove(&request).unwrap_or_default()
    }

    /// The asker lets go of the live query (or of a call it began with `ask`).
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

    /// The node ends the subscription and does not answer the next one (it has no room) until
    /// `resume_subscription`.
    pub fn drop_subscription(&mut self) {
        let subscription = self.subscription.take().expect("a subscription");
        self.hold_subscription = true;
        broker::reply(
            plugin,
            subscription,
            ERROR,
            psio::to_pssz(&"no-place: the node has no room".to_string()),
        );
        self.serve(None);
    }

    /// The node answers the subscription that waits.
    pub fn resume_subscription(&mut self) {
        self.hold_subscription = false;
        let subscription = self.subscription.expect("a subscription that waits");
        broker::reply(
            plugin,
            subscription,
            NEXT,
            psio::to_pssz(&Update {
                block: 1,
                answer: Some(Vec::new()),
                events: Vec::new(),
            }),
        );
        self.serve(None);
    }

    /// The chain's events since the last delivery that this user may read, to the subscription. Whether any were sent.
    pub fn pump(&mut self) -> bool {
        self.timers();
        let Some(subscription) = self.subscription.filter(|_| !self.hold_subscription) else {
            return false;
        };
        let me = account(&self.user);
        let (mut events, mut mails) = (Vec::new(), Vec::new());
        {
            let chain = self.chain.lock().unwrap();
            for (readers, body) in &chain.events[self.sent_events..] {
                if readers.as_ref().is_none_or(|readers| readers.contains(&me)) {
                    let is_mail = event_wire::unpack_body(body)
                        .is_some_and(|(_, index, _)| index == events::index::MAIL);
                    if is_mail && mails.len() < self.delay_mails {
                        mails.push(body.clone());
                    } else {
                        events.push(body.clone());
                    }
                }
            }
            self.sent_events = chain.events.len();
        }
        self.delay_mails = 0;
        events.extend(mails);
        if events.is_empty() {
            return false;
        }
        broker::reply(
            plugin,
            subscription,
            NEXT,
            psio::to_pssz(&Update {
                block: 2,
                answer: None,
                events,
            }),
        );
        self.serve(None);
        true
    }

    /// What the page does when it hears `sync_wanted`: it calls `sync`. Whether it did.
    pub fn page(&mut self) -> bool {
        if !std::mem::take(&mut self.sync_wanted) {
            return false;
        }
        self.raw("sync", psio::to_pssz(&())).unwrap();
        true
    }

    /// Time passes on this device.
    pub fn wait(&mut self, ms: u64) {
        broker::advance(ms);
        self.timers();
    }

    /// The timers that are due ring: no page asked for what they do.
    fn timers(&mut self) {
        let now = psibase_client_plugin::now_ms();
        let due: Vec<u64> = self
            .sleepers
            .iter()
            .filter(|(at, _)| *at <= now)
            .map(|(_, id)| *id)
            .collect();
        if due.is_empty() {
            return;
        }
        self.sleepers.retain(|(at, _)| *at > now);
        let serving = std::mem::replace(&mut self.serving, 0);
        for id in due {
            broker::reply(plugin, id, OK, Vec::new());
        }
        self.serve(None);
        self.serving = serving;
    }

    /// The events the plugin told its views since this was last asked.
    pub fn take_events(&mut self) -> Vec<(String, Vec<u8>)> {
        let new = self.events[self.taken..].to_vec();
        self.taken = self.events.len();
        new
    }

    pub fn heard(&self, event: &str) -> usize {
        self.events.iter().filter(|(name, _)| name == event).count()
    }
}

// -------------------------------------------------------------- a device

type Job = Box<dyn FnOnce(&mut Host) + Send>;

/// One device: an instance of the plugin and its host, on a thread of its own.
pub struct Peer {
    pub user: String,
    jobs: Sender<Job>,
    thread: Option<JoinHandle<Store>>,
}

impl Peer {
    pub fn start(chain: &Shared, user: &str, store: Store) -> Peer {
        let (jobs, todo) = channel::<Job>();
        let (chain, name) = (chain.clone(), user.to_string());
        let thread = std::thread::Builder::new()
            .name(user.to_string())
            .spawn(move || {
                let mut host = Host::start(&name, chain, store);
                for job in todo {
                    job(&mut host);
                }
                host.store
            })
            .unwrap();
        Peer {
            user: user.to_string(),
            jobs,
            thread: Some(thread),
        }
    }

    /// Runs `job` on the device's thread, with its host.
    pub fn on<R: Send + 'static>(&self, job: impl FnOnce(&mut Host) -> R + Send + 'static) -> R {
        let (done, result) = channel();
        self.jobs
            .send(Box::new(move |host| {
                let _ = done.send(job(host));
            }))
            .expect("the device is running");
        result
            .recv()
            .unwrap_or_else(|_| panic!("{}'s device panicked", self.user))
    }

    /// The device is switched off: what its host kept on it.
    pub fn stop(mut self) -> Store {
        let thread = self.thread.take().unwrap();
        drop(self);
        thread.join().expect("the device ended well")
    }

    /// A call of the page, with its arguments as a tuple.
    pub fn try_call<A, R>(&self, method: &'static str, arguments: A) -> Result<R, String>
    where
        A: psio::pssz::PsszPack<psio::Pssz> + Send + 'static,
        R: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz> + Send + 'static,
    {
        self.on(move |host| {
            host.raw(method, psio::to_pssz(&arguments))
                .map(|body| psio::from_pssz::<R>(&body).unwrap_or_else(|e| panic!("{method}: {e}")))
        })
    }

    pub fn call<A, R>(&self, method: &'static str, arguments: A) -> R
    where
        A: psio::pssz::PsszPack<psio::Pssz> + Send + 'static,
        R: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz> + Send + 'static,
    {
        self.try_call(method, arguments)
            .unwrap_or_else(|error| panic!("{}: {method}: {error}", self.user))
    }

    /// A call of the page that answers nothing.
    pub fn try_done<A>(&self, method: &'static str, arguments: A) -> Result<(), String>
    where
        A: psio::pssz::PsszPack<psio::Pssz> + Send + 'static,
    {
        self.on(move |host| host.raw(method, psio::to_pssz(&arguments)).map(|_| ()))
    }
    pub fn done<A>(&self, method: &'static str, arguments: A)
    where
        A: psio::pssz::PsszPack<psio::Pssz> + Send + 'static,
    {
        self.try_done(method, arguments)
            .unwrap_or_else(|error| panic!("{}: {method}: {error}", self.user))
    }

    pub fn status(&self) -> Status {
        self.call("status", ())
    }
    pub fn unlock(&self) -> Status {
        self.call("unlock", (seed(&self.user),))
    }
    pub fn publish(&self) -> Status {
        self.call("publish_keys", ())
    }
    pub fn open_dm(&self, with: &str) -> String {
        self.call("open_dm", (with.to_string(),))
    }
    pub fn try_send(&self, conv: &str, text: &str) -> Result<String, String> {
        self.try_call(
            "send_text",
            (
                conv.to_string(),
                text.to_string(),
                None::<String>,
                Vec::<OutAttachment>::new(),
            ),
        )
    }
    pub fn send(&self, conv: &str, text: &str) -> String {
        self.try_send(conv, text)
            .unwrap_or_else(|error| panic!("{}: send_text: {error}", self.user))
    }
    pub fn send_with(
        &self,
        conv: &str,
        text: &str,
        reply_to: Option<String>,
        attachments: Vec<OutAttachment>,
    ) -> String {
        self.call(
            "send_text",
            (conv.to_string(), text.to_string(), reply_to, attachments),
        )
    }
    /// `send_text` up to its transaction, which the host holds: the call's number.
    pub fn send_held(&self, conv: &str, text: &str) -> u64 {
        let body = psio::to_pssz(&(
            conv.to_string(),
            text.to_string(),
            None::<String>,
            Vec::<OutAttachment>::new(),
        ));
        self.on(move |host| {
            host.park = true;
            let request = host.begin("send_text", body);
            host.serve(None);
            request
        })
    }
    /// The held transaction is signed; what the call answers.
    pub fn release(&self, request: u64) -> Result<String, String> {
        self.on(move |host| {
            host.release(request)
                .map(|body| psio::from_pssz::<String>(&body).unwrap())
        })
    }
    pub fn react(&self, conv: &str, target: &str, emoji: &str, on: bool) {
        self.done(
            "react",
            (conv.to_string(), target.to_string(), emoji.to_string(), on),
        )
    }
    pub fn heard(&self, event: &'static str) -> usize {
        self.on(move |host| host.heard(event))
    }
    pub fn take_events(&self) -> Vec<(String, Vec<u8>)> {
        self.on(|host| host.take_events())
    }
    pub fn wait(&self, ms: u64) {
        self.on(move |host| host.wait(ms))
    }
    /// What this device's clock says.
    pub fn clock(&self) -> u64 {
        self.on(|_| psibase_client_plugin::now_ms())
    }
    /// This device's clock is brought up to `other`'s (every played device has its own, which starts anew
    /// with it; real ones agree to within seconds, and a line stands at the time its sender's says).
    pub fn level_with(&self, other: &Peer) {
        self.wait(other.clock().saturating_sub(self.clock()));
    }
    /// The actions of each transaction of this device's account, in order.
    pub fn applied(&self) -> Vec<Vec<String>> {
        let user = self.user.clone();
        self.on(move |host| host.chain.lock().unwrap().applied_by(&user))
    }
    pub fn mark_read(&self, conv: &str) {
        self.done("mark_read", (conv.to_string(),))
    }
    pub fn convs(&self) -> Vec<ConvLine> {
        self.call::<_, Connection<ConvLine>>("conversations", (Page::first(100),))
            .edges
            .into_iter()
            .map(|edge| edge.node)
            .collect()
    }
    pub fn conv(&self, conv: &str) -> Option<ConvLine> {
        self.convs().into_iter().find(|line| line.conv == conv)
    }
    /// Chat's own view opens the live query `text`.
    pub fn ask(&self, text: &str) -> Asked {
        let query = Prepared::new(text);
        let bytes = query.request("{}");
        let request = self.on(move |host| host.open("chat", VIEW, bytes));
        Asked { request, query }
    }
    /// What the items say that came for an open query since this was last asked, in order.
    pub fn said(&self, asked: &Asked) -> Vec<serde_json::Value> {
        let request = asked.request;
        self.on(move |host| host.items(request))
            .iter()
            .map(|item| asked.query.read(&item.answer))
            .collect()
    }
    /// WHAT THE PLUGIN ANSWERS THE QUERY `text` NOW: the view opens it, takes its one answer and lets
    /// go of it. (A query asks nobody and starts nothing.)
    #[track_caller]
    pub fn answer(&self, text: &str) -> serde_json::Value {
        let asked = self.ask(text);
        let mut said = self.said(&asked);
        let request = asked.request;
        let ended = self.on(move |host| {
            host.withdraw(request);
            host.ended.get(&request).cloned()
        });
        assert_eq!(
            said.len(),
            1,
            "{}: one answer to {text}: {said:?}; the query ended: {ended:?}",
            self.user
        );
        said.remove(0)
    }
    /// THE VIEW OPENS `conv` (the intent `opened`: the work that starts), and what the query
    /// `conversation` says of it then.
    #[track_caller]
    pub fn info(&self, conv: &str) -> ConvInfo {
        self.done("opened", (conv.to_string(),));
        let says = self.answer(&format!(
            "{{ conversation(conv: \"{conv}\") {{ conv group title admin members {{ account name nickname \
             avatar online }} request safetyChanged draft left picture direct }} }}"
        ));
        let info = &says["data"]["conversation"];
        assert!(info.is_object(), "{}: {conv}: {says}", self.user);
        ConvInfo {
            conv: text_of(&info["conv"]),
            group: flag_of(&info["group"]),
            title: text_of(&info["title"]),
            admin: info["admin"].as_str().map(str::to_string),
            members: each_of(&info["members"], |member| Member {
                account: text_of(&member["account"]),
                name: text_of(&member["name"]),
                nickname: text_of(&member["nickname"]),
                avatar: text_of(&member["avatar"]),
                online: flag_of(&member["online"]),
            }),
            request: flag_of(&info["request"]),
            safety_changed: flag_of(&info["safetyChanged"]),
            draft: text_of(&info["draft"]),
            left: flag_of(&info["left"]),
            picture: info["picture"].as_str().map(str::to_string),
            direct: flag_of(&info["direct"]),
        }
    }
    /// The lines of `conv` as the query `messages` says them: its hundred newest, the oldest first.
    #[track_caller]
    pub fn lines(&self, conv: &str) -> Vec<MessageLine> {
        let says = self.answer(&format!(
            "{{ messages(conv: \"{conv}\", last: 100) {{ nodes {{ id from mine sentMs kind text replyTo \
             replyPreview reactions {{ emoji by }} attachments {{ index name mime size }} state note }} }} }}"
        ));
        let lines = &says["data"]["messages"]["nodes"];
        assert!(lines.is_array(), "{}: {conv}: {says}", self.user);
        each_of(lines, |line| MessageLine {
            id: text_of(&line["id"]),
            from: text_of(&line["from"]),
            mine: flag_of(&line["mine"]),
            sent_ms: number_of(&line["sentMs"]),
            kind: text_of(&line["kind"]),
            text: text_of(&line["text"]),
            reply_to: line["replyTo"].as_str().map(str::to_string),
            reply_preview: line["replyPreview"].as_str().map(str::to_string),
            reactions: each_of(&line["reactions"], |reaction| Reaction {
                emoji: text_of(&reaction["emoji"]),
                by: each_of(&reaction["by"], text_of),
            }),
            attachments: each_of(&line["attachments"], |file| AttachmentLine {
                index: number_of(&file["index"]) as u32,
                name: text_of(&file["name"]),
                mime: text_of(&file["mime"]),
                size: number_of(&file["size"]) as u32,
            }),
            state: text_of(&line["state"]),
            note: text_of(&line["note"]),
        })
    }
    /// The texts of a conversation's text lines, oldest first.
    pub fn texts(&self, conv: &str) -> Vec<String> {
        self.lines(conv)
            .into_iter()
            .filter(|line| line.kind == "text")
            .map(|line| line.text)
            .collect()
    }
    pub fn line(&self, conv: &str, id: &str) -> MessageLine {
        self.lines(conv)
            .into_iter()
            .find(|line| line.id == id)
            .unwrap_or_else(|| panic!("{} has no line {id}", self.user))
    }
    /// How many transactions of this device's account the chain applied.
    pub fn transactions(&self) -> usize {
        let user = self.user.clone();
        self.on(move |host| host.chain.lock().unwrap().applied_by(&user).len())
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        // (The thread ends when its jobs do.)
    }
}

// ------------------------------------------------------------- the world

pub struct World {
    pub chain: Shared,
}

impl World {
    pub fn new() -> World {
        World {
            chain: Arc::new(Mutex::new(Chain::default())),
        }
    }

    /// An account of the network that never opened Chat: it exists, and has no chat key.
    pub fn account(&self, user: &str) {
        self.chain(|chain| {
            chain.accounts.insert(account(user));
            chain.spellings.insert(account(user), user.to_string());
        });
    }

    /// A device of `user` that kept nothing, with its seed opened; not published.
    pub fn device(&self, user: &str) -> Peer {
        self.account(user);
        let peer = Peer::start(&self.chain, user, Store::default());
        peer.unlock();
        peer
    }

    /// A device of `user` whose keys are on the chain.
    pub fn member(&self, user: &str) -> Peer {
        let peer = self.device(user);
        assert!(peer.publish().published);
        peer
    }

    /// A device switched on again over what it kept, with the same seed.
    pub fn restart(&self, peer: Peer) -> Peer {
        let user = peer.user.clone();
        let peer = Peer::start(&self.chain, &user, peer.stop());
        peer.unlock();
        peer
    }

    /// Everything that follows from what was done: events are delivered,
    /// each page answers `sync_wanted`, until nothing moves.
    pub fn settle(&self, peers: &[&Peer]) {
        for _ in 0..100 {
            let mut any = false;
            for peer in peers {
                any |= peer.on(|host| {
                    let pumped = host.pump();
                    host.page() || pumped
                });
            }
            if !any {
                return;
            }
        }
        panic!("the devices never came to rest");
    }

    pub fn chain<R>(&self, read: impl FnOnce(&mut Chain) -> R) -> R {
        read(&mut self.chain.lock().unwrap())
    }
}

// ------------------------------------------------------- a view's queries

/// A live query that Chat's own view has open on a device ([`Peer::ask`]).
pub struct Asked {
    request: u64,
    query: Prepared,
}

// What an answer says, as the test's own types. (Each panics on what is not of the type: the schema
// says what a field is, and an answer that is not so is a failure of the test.)
#[track_caller]
fn text_of(says: &serde_json::Value) -> String {
    says.as_str()
        .unwrap_or_else(|| panic!("a text: {says}"))
        .to_string()
}
#[track_caller]
fn flag_of(says: &serde_json::Value) -> bool {
    says.as_bool()
        .unwrap_or_else(|| panic!("yes or no: {says}"))
}
#[track_caller]
fn number_of(says: &serde_json::Value) -> u64 {
    says.as_u64().unwrap_or_else(|| panic!("a number: {says}"))
}
#[track_caller]
fn each_of<T>(says: &serde_json::Value, one: impl Fn(&serde_json::Value) -> T) -> Vec<T> {
    says.as_array()
        .unwrap_or_else(|| panic!("a list: {says}"))
        .iter()
        .map(one)
        .collect()
}

// ------------------------------------------------------- a prepared query

/// A query prepared against the schema the plugin publishes, as a view has it when it is built; here,
/// with the compiler at hand.
pub struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    pub fn new(text: &str) -> Prepared {
        Prepared::fitting(text).unwrap_or_else(|why| panic!("{text}: {why}"))
    }

    /// The same of a text that may not fit the schema: then, why it does not.
    pub fn fitting(text: &str) -> Result<Prepared, String> {
        let schema = psio::graphql::GqlSchema::from_bytes(chat_client_plugin::api::live::SCHEMA)
            .expect("the published schema");
        let query = psio::graphql::Query::prepare(
            &schema,
            text,
            None,
            &psio::graphql::Variables::new(),
            None,
        )
        .map_err(|e| format!("{e:?}"))?;
        Ok(Prepared { schema, query })
    }

    /// The request's bytes, with these values of its parameters (JSON).
    pub fn request(&self, values: &str) -> Vec<u8> {
        self.request_of(values)
            .unwrap_or_else(|why| panic!("{values}: {why}"))
    }

    /// The same of values that may not be of the parameters' types: then, why they are not.
    pub fn request_of(&self, values: &str) -> Result<Vec<u8>, String> {
        let values = psio::graphql::variables_from_json(values).map_err(|e| format!("{e:?}"))?;
        self.query
            .request(&self.schema, &values, None)
            .map_err(|e| format!("{e:?}"))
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
