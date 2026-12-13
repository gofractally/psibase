//! Chat's plugin against a played host and a played chain: no node and no
//! broker.
//!
//! THE CHAIN ([`Chain`]) does what the service `chat` does with `send`,
//! `ack` and `signal` (the same bounds, the same refusals, the same events
//! to the same readers), and answers the queries the plugin makes as its
//! host would (GraphQL text in, the JSON of a GraphQL answer out). That
//! the REAL service answers these texts in this shape is a chain test
//! (`service/src/tests.rs`). It also holds THE KEY ROOTS the accounts
//! published (`Chain::roots`), which the plugin of `key-roots` answers
//! from (`roots_of`).
//!
//! THE VAULT of a device ([`Vault`]) is played too: it has the account's
//! vault secret (what the passkey gives), makes the account's private keys
//! in Chat from it as the real one does (`psibase_app_keys`), and answers
//! the host's `app_decap` and `app_sign`: locked, kept apart, or opened
//! with another passkey, it refuses in the real host's words.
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
pub use chat_client_plugin::api::{ConvInfo, ConvLine, MessageLine, OutAttachment, Person, Status};
use chat_wire::events::{self, Event};
use chat_wire::limits::*;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, NEXT, OK, VIEWS};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied, Update};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use psibase_client_plugin::{Connection, Page};
use std::collections::BTreeMap;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

pub const VIEW: &str = "chat/view";
/// The network's id, in hex, as a host gives it at login.
pub const CHAIN_ID: &str = "c0ffee00c0ffee00c0ffee00c0ffee00c0ffee00c0ffee00c0ffee00c0ffee00";

/// The network's id as bytes.
pub fn chain_id() -> [u8; 32] {
    psio::hex::from_hex(CHAIN_ID).unwrap().try_into().unwrap()
}

pub fn account(name: &str) -> u64 {
    psibase::AccountNumber::from_exact(name).unwrap().value
}

pub fn name(account: u64) -> String {
    psibase::AccountNumber::new(account).to_string()
}

/// What an account's passkey gives its vault in these tests: the secret its key roots are made from.
pub fn secret(user: &str) -> [u8; 32] {
    let mut secret = [7u8; 32];
    secret[..user.len()].copy_from_slice(user.as_bytes());
    secret
}

/// THE ACCOUNT'S VAULT, as a test plays it apart from any device (to seal
/// or sign what a device is then sent): `chat-core`'s own test vault.
#[path = "../../../core/tests/common/mod.rs"]
pub mod vault;
pub use vault::Who;

/// The vault of `user` at version 1 of its roots.
pub fn who(user: &str) -> Who {
    Who::of(account(user), 1, secret(user), chain_id())
}

/// The key roots an account with this vault secret publishes, as the directory answers them.
pub fn entry(user: &str, version: u32, secret: &[u8; 32]) -> key_roots_client_api::Entry {
    let root = |kind| {
        psibase_app_keys::root_private(secret, &chain_id(), account(user), kind)
            .unwrap()
            .public()
            .unwrap()
            .encode()
            .to_vec()
    };
    key_roots_client_api::Entry {
        account: user.to_string(),
        state: key_roots_client_api::state::ROOTS,
        version,
        suite: psibase_app_keys::SUITE,
        enc_root: root(psibase_app_keys::KIND_ENC),
        sig_root: root(psibase_app_keys::KIND_SIG),
    }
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
    /// THE KEY ROOTS the accounts published (the service `key-roots`): account -> (version, the vault secret
    /// they were made from; the chain has only the public roots, which `roots_of` answers).
    pub roots: BTreeMap<u64, (u32, [u8; 32])>,
    /// The accounts of the network that have published no roots (one that has, exists).
    pub accounts: std::collections::BTreeSet<u64>,
    /// How often the directory of key roots was asked, and for how many accounts.
    pub roots_asked: (usize, usize),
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
    /// THE ACCOUNTS' FILES: Chat's folder in each (what the plugin of Files answers Chat's), by user.
    pub files: BTreeMap<String, Folder>,
}

/// Chat's folder in one account's Files, as the plugin of Files has it.
#[derive(Debug, Clone, Default)]
pub struct Folder {
    /// The person gave Chat room: this many bytes.
    pub granted: bool,
    pub quota: u64,
    pub files: BTreeMap<String, Vec<u8>>,
    /// What the person answers Files' question when Chat asks for a first grant: None, they are being asked
    /// (the question waits); Some(0), they said no; otherwise the bytes they gave.
    pub answer: Option<u64>,
    /// Every call Chat's plugin made, in order.
    pub calls: Vec<String>,
    /// What Chat asked for, each time it asked for a grant.
    pub asked_for: Vec<u64>,
}

impl Folder {
    pub fn used(&self) -> u64 {
        self.files
            .iter()
            .map(|(name, bytes)| (name.len() + bytes.len()) as u64)
            .sum()
    }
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

    /// What the directory of key roots says of these names.
    pub fn roots_of(&mut self, names: &[String]) -> Vec<key_roots_client_api::Entry> {
        self.roots_asked = (self.roots_asked.0 + 1, self.roots_asked.1 + names.len());
        names
            .iter()
            .map(|name| match self.roots.get(&account(name)) {
                Some((version, secret)) => entry(name, *version, secret),
                None => key_roots_client_api::Entry {
                    account: name.clone(),
                    state: if self.accounts.contains(&account(name)) {
                        key_roots_client_api::state::NO_ROOTS
                    } else {
                        key_roots_client_api::state::NO_ACCOUNT
                    },
                    ..Default::default()
                },
            })
            .collect()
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

// -------------------------------------------------------------- the vault

/// The account's vault on a device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vault {
    /// Open, with this secret (what the passkey that opened it gives).
    Open([u8; 32]),
    Locked,
    /// The browser keeps the vault's storage apart from the page.
    Apart,
}

impl Vault {
    /// The user's private key of `kind` in the app `chat`, and what it is bound to: or the host's refusal.
    /// `expected`: the public key the plugin derived from the chain's roots; another is `other-passkey`.
    fn keys(
        &self,
        user: &str,
        expected: &[u8],
        kind: u8,
    ) -> Result<([u8; 32], psibase_app_keys::Scope), String> {
        let secret = match self {
            Vault::Open(secret) => secret,
            Vault::Locked => {
                return Err(
                    "vault-locked: your vault is locked on this device: open it with your passkey"
                        .to_string(),
                )
            }
            Vault::Apart => {
                return Err(
                    "vault-apart: this browser keeps your vault apart from this page".to_string(),
                )
            }
        };
        let app = account("chat");
        let root =
            psibase_app_keys::root_private(secret, &chain_id(), account(user), kind).unwrap();
        let public = psibase_app_keys::app_public(&root.public().unwrap(), app).unwrap();
        if !expected.is_empty() && expected != public {
            return Err("other-passkey: this device's passkey is not the one your account's key roots were made with".to_string());
        }
        Ok((
            psibase_app_keys::app_private(&root, app).unwrap(),
            psibase_app_keys::Scope {
                chain_id: chain_id(),
                account: account(user),
                app,
            },
        ))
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
    /// THE ACCOUNT'S VAULT ON THIS DEVICE.
    pub vault: Vault,
    /// How often the vault was asked to open (`app_decap`: calls, items) and to sign (`app_sign`: calls, items).
    pub decaps: (usize, usize),
    pub signs: (usize, usize),
    /// The contexts the vault was asked the account's own secret for (`app_secret`), in order.
    pub secrets: Vec<Vec<u8>>,
    next: u64,
    /// TIMERS: a sleep of [`TIMER_MS`] or more is not answered at once (as the short pauses are, which
    /// only move the clock): it is answered when this device's clock has passed it (`wait`, or the
    /// time other things took). (When it is due, the request.)
    sleepers: Vec<(u64, u64)>,
    /// How many of `events` a test has taken (`take_events`).
    taken: usize,
}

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
            serving: 0,
            contacts: Some(BTreeMap::new()),
            contacts_asked: 0,
            profiles: Some(BTreeMap::new()),
            profiles_asked: 0,
            vault: Vault::Open(secret(user)),
            decaps: (0, 0),
            secrets: Vec::new(),
            signs: (0, 0),
            next: 10,
            sleepers: Vec::new(),
            taken: 0,
        };
        broker::login(plugin, user, "chat", CHAIN_ID);
        host.serve(None);
        host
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
                psio::to_pssz(&format!(
                    "chain: service 'chat' aborted with message: {why}"
                )),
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
                    // THE PLUGIN OF FILES, for Chat's own folder in the signed-in account's files.
                    "ipfs" => {
                        use ipfs_client_api::apps::Usage;
                        let mut chain = self.chain.lock().unwrap();
                        let folder = chain.files.entry(self.user.clone()).or_default();
                        folder.calls.push(envelope.method.clone());
                        let usage = |folder: &Folder| Usage {
                            granted: folder.granted,
                            quota: if folder.granted { folder.quota } else { 0 },
                            used: folder.used(),
                        };
                        let answer: Result<Vec<u8>, String> = match envelope.method.as_str() {
                            "app_usage" => Ok(psio::to_pssz(&usage(folder))),
                            "app_read" => {
                                let (path,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                                Ok(psio::to_pssz(&folder.files.get(&path).cloned()))
                            }
                            "app_request" => {
                                let (_tier, bytes): (u8, u64) =
                                    psio::from_pssz(&envelope.body).unwrap();
                                folder.asked_for.push(bytes);
                                match folder.answer {
                                    _ if folder.granted => Ok(psio::to_pssz(&usage(folder))),
                                    None => Err("needs-user: ipfs grant-chat: whether chat may keep files for you is yours to decide, in Files".to_string()),
                                    Some(0) => Err("declined: you did not let chat keep files for you".to_string()),
                                    Some(given) => {
                                        (folder.granted, folder.quota) = (true, given);
                                        Ok(psio::to_pssz(&usage(folder)))
                                    }
                                }
                            }
                            "app_write" => {
                                let (path, bytes): (String, Vec<u8>) =
                                    psio::from_pssz(&envelope.body).unwrap();
                                let after = folder.used()
                                    - folder
                                        .files
                                        .get(&path)
                                        .map_or(0, |old| (path.len() + old.len()) as u64)
                                    + (path.len() + bytes.len()) as u64;
                                if !folder.granted {
                                    Err("chain: service 'ipfs' aborted with message: that app has no grant to store in your files".to_string())
                                } else if after > folder.quota {
                                    Err("chain: service 'ipfs' aborted with message: that would take the app's folder over the quota you gave it".to_string())
                                } else {
                                    folder.files.insert(path, bytes);
                                    Ok(Vec::new())
                                }
                            }
                            other => panic!("the plugin asked Files for {other}"),
                        };
                        drop(chain);
                        match answer {
                            Ok(body) => broker::reply(plugin, id, OK, body),
                            Err(words) => broker::reply(plugin, id, ERROR, psio::to_pssz(&words)),
                        }
                        continue;
                    }
                    "key-roots" => {
                        assert_eq!(envelope.method, "roots_of");
                        let (names,): (Vec<String>,) = psio::from_pssz(&envelope.body).unwrap();
                        assert!(
                            names.len() <= key_roots_client_api::MAX_ACCOUNTS,
                            "at most 64 accounts a question"
                        );
                        broker::reply(
                            plugin,
                            id,
                            OK,
                            psio::to_pssz(&self.chain.lock().unwrap().roots_of(&names)),
                        );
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
                    "app_secret" => {
                        let a: args::app_secret = psio::from_pssz(&envelope.body).unwrap();
                        self.secrets.push(a.context.clone());
                        // (The vault checks the key the plugin expects, then makes the secret from the root.)
                        let answer = self
                            .vault
                            .keys(&self.user, &a.expected, psibase_app_keys::KIND_ENC)
                            .and_then(|(_, scope)| {
                                let Vault::Open(secret) = &self.vault else {
                                    unreachable!("it gave a key")
                                };
                                let root = psibase_app_keys::root_private(
                                    secret,
                                    &chain_id(),
                                    account(&self.user),
                                    psibase_app_keys::KIND_ENC,
                                )
                                .unwrap();
                                psibase_app_keys::app_secret(&root, &scope, &a.context)
                                    .map(|secret| secret.to_vec())
                                    .map_err(|_| {
                                        "host: app_secret: a context is 1 to 256 bytes".to_string()
                                    })
                            });
                        match answer {
                            Ok(secret) => broker::reply(plugin, id, OK, psio::to_pssz(&secret)),
                            Err(words) => broker::reply(plugin, id, ERROR, psio::to_pssz(&words)),
                        }
                        continue;
                    }
                    "app_decap" => {
                        let a: args::app_decap = psio::from_pssz(&envelope.body).unwrap();
                        self.decaps = (self.decaps.0 + 1, self.decaps.1 + a.items.len());
                        let answer = self
                            .vault
                            .keys(&self.user, &a.expected, psibase_app_keys::KIND_ENC)
                            .and_then(|(key, scope)| {
                                a.items
                                    .iter()
                                    .map(|item| {
                                        let eph =
                                            <[u8; 33]>::try_from(&item.eph[..]).map_err(|_| {
                                                "host: app_decap: a one-time key is 33 bytes"
                                                    .to_string()
                                            })?;
                                        psibase_app_keys::decapsulate(
                                            &key,
                                            &scope,
                                            &item.context,
                                            &eph,
                                        )
                                        .map(|secret| secret.to_vec())
                                        .map_err(|_| {
                                            "host: app_decap: not a one-time key".to_string()
                                        })
                                    })
                                    .collect::<Result<Vec<Vec<u8>>, String>>()
                            });
                        match answer {
                            Ok(secrets) => broker::reply(plugin, id, OK, psio::to_pssz(&secrets)),
                            Err(words) => broker::reply(plugin, id, ERROR, psio::to_pssz(&words)),
                        }
                        continue;
                    }
                    "app_sign" => {
                        let a: args::app_sign = psio::from_pssz(&envelope.body).unwrap();
                        self.signs = (self.signs.0 + 1, self.signs.1 + a.items.len());
                        let answer = self
                            .vault
                            .keys(&self.user, &a.expected, psibase_app_keys::KIND_SIG)
                            .and_then(|(key, scope)| {
                                a.items
                                    .iter()
                                    .map(|item| {
                                        let digest = <[u8; 32]>::try_from(&item.digest[..])
                                            .map_err(|_| {
                                                "host: app_sign: a digest is 32 bytes".to_string()
                                            })?;
                                        psibase_app_keys::sign_for(
                                            &key,
                                            &scope,
                                            &item.context,
                                            &digest,
                                        )
                                        .map(|sig| sig.to_vec())
                                        .map_err(|_| "host: app_sign: not signed".to_string())
                                    })
                                    .collect::<Result<Vec<Vec<u8>>, String>>()
                            });
                        match answer {
                            Ok(sigs) => broker::reply(plugin, id, OK, psio::to_pssz(&sigs)),
                            Err(words) => broker::reply(plugin, id, ERROR, psio::to_pssz(&words)),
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

    /// The chain's events since the last delivery that this user may read, to the subscription. Whether any were sent.
    pub fn pump(&mut self) -> bool {
        self.timers();
        let Some(subscription) = self.subscription else {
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
    /// The page opens Chat: what `open` answers.
    pub fn open(&self) -> Status {
        self.call("open", ())
    }
    /// How often this device's vault was asked to open, and for how many slots.
    pub fn decaps(&self) -> (usize, usize) {
        self.on(|host| host.decaps)
    }
    /// The contexts this device's vault was asked the account's own secret for.
    pub fn secrets(&self) -> Vec<Vec<u8>> {
        self.on(|host| host.secrets.clone())
    }
    /// How often this device's vault was asked to sign, and how many things.
    pub fn signs(&self) -> (usize, usize) {
        self.on(|host| host.signs)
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
    pub fn info(&self, conv: &str) -> ConvInfo {
        self.call("conversation", (conv.to_string(),))
    }
    pub fn lines(&self, conv: &str) -> Vec<MessageLine> {
        self.call::<_, Connection<MessageLine>>("messages", (conv.to_string(), Page::last(100)))
            .edges
            .into_iter()
            .map(|edge| edge.node)
            .collect()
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

    /// An account of the network that has published no key roots (it never signed in since accounts have them).
    pub fn account(&self, user: &str) {
        self.chain(|chain| chain.accounts.insert(account(user)));
    }

    /// WHAT THE PLATFORM DOES AT SIGN-IN: the account's key roots, made from its vault's secret, are on the chain.
    pub fn sign_in(&self, user: &str) {
        self.chain(|chain| {
            chain.accounts.insert(account(user));
            chain
                .roots
                .entry(account(user))
                .or_insert((1, secret(user)));
        });
    }

    /// A device of `user` that kept nothing, with Chat open: its roots are on the chain and its vault is open.
    pub fn member(&self, user: &str) -> Peer {
        self.sign_in(user);
        let peer = Peer::start(&self.chain, user, Store::default());
        assert_eq!(peer.open().keys, "ready");
        peer
    }

    /// A device switched on again over what it kept: Chat is opened again.
    pub fn restart(&self, peer: Peer) -> Peer {
        let user = peer.user.clone();
        let peer = Peer::start(&self.chain, &user, peer.stop());
        assert_eq!(peer.open().keys, "ready");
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

    /// Chat's folder in `user`'s Files.
    pub fn files<R>(&self, user: &str, with: impl FnOnce(&mut Folder) -> R) -> R {
        self.chain(|chain| with(chain.files.entry(user.to_string()).or_default()))
    }

    pub fn chain<R>(&self, read: impl FnOnce(&mut Chain) -> R) -> R {
        read(&mut self.chain.lock().unwrap())
    }
}
