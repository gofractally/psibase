//! A team's people with real keys, each on a device of their own, and a
//! played world around Teams' plugin: no node, no broker, no browser.
//!
//! A DEVICE is one instance of the plugin with its host, on a thread of its
//! own ([`Peer`]): what the plugin holds in memory is that device's, and its
//! clock is that device's. What the device keeps (the plugin's table) is
//! the world's, under the device's name, so a second page on one device and
//! a plugin that is started again find it.
//!
//! A PERSON's vault is played with the same library the real vault uses
//! (`psibase_app_keys`): the account's master from a secret, its
//! first-contact key (published), the app's child of it (what a teammate
//! seals to), and the app's own plain key `enc`. So a box is sealed and
//! opened here by the code that seals and opens it on a network.
//!
//! THE WORLD is what every device reaches through its host: every account's
//! folder of this app in Files, and the names Profiles holds.

#![allow(dead_code)]

use key_roots_client_api::{self as roots, key_kind, key_state, KeyOf};
use psibase_app_keys as keys;
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK, VIEWS};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{app_key, AppKey, DecapItem};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use teams_client_plugin::__dispatcher as plugin;
use teams_client_plugin::api::{Line, NewMessage, Team, TeamRef, Unread};
use teams_client_plugin::fold::{Entry, Stored, StoredDirect};

pub const APP: &str = "teams";
pub const VIEW: &str = "teams/view";
pub const CHAIN_HEX: &str = "0707070707070707070707070707070707070707070707070707070707070707";
pub const CHAIN: [u8; 32] = [7u8; 32];

/// When every device's clock begins.
pub const START_MS: u64 = 1_800_000_000_000;

/// An account's number.
pub fn number(name: &str) -> u64 {
    roots::number_of(name).unwrap_or_else(|| panic!("{name} is not an account's name"))
}

/// A person's vault.
pub struct Vault {
    pub name: String,
    master: keys::Master,
}

impl Vault {
    pub fn of(name: &str) -> Vault {
        let mut secret = [3u8; 32];
        secret[..name.len()].copy_from_slice(name.as_bytes());
        Vault {
            name: name.to_string(),
            master: keys::Master::derive(&secret, &CHAIN, number(name), 0).unwrap(),
        }
    }

    /// The account's published first-contact key: 65 bytes.
    fn published(&self) -> Vec<u8> {
        self.master
            .first_contact()
            .unwrap()
            .public()
            .unwrap()
            .encode()
            .to_vec()
    }

    /// What a teammate seals to for this account in the app.
    fn receiver_key(&self) -> [u8; 33] {
        roots::first_contact_key(&self.published(), APP).unwrap()
    }

    fn private(&self, key: &AppKey) -> [u8; 32] {
        match key.kind {
            app_key::FIRST_CONTACT => {
                keys::child_private(&self.master.first_contact().unwrap(), number(APP)).unwrap()
            }
            app_key::PLAIN => self
                .master
                .extension(number(APP))
                .unwrap()
                .plain(&key.label)
                .unwrap(),
            other => panic!("the plugin asked the vault for a key of kind {other}"),
        }
    }

    /// The account's own key in the app under `label`.
    fn own_key(&self, label: &str) -> [u8; 33] {
        keys::public_key(&self.private(&AppKey::plain(label))).unwrap()
    }

    /// The vault's `app_decap`: a secret for every item, whether or not it opens anything.
    pub fn decap(&self, key: &AppKey, items: &[DecapItem]) -> Vec<Vec<u8>> {
        let secret = self.private(key);
        let scope = keys::Scope {
            chain_id: CHAIN,
            account: number(&self.name),
            app: number(APP),
        };
        items
            .iter()
            .map(|item| {
                keys::decapsulate(
                    &secret,
                    &scope,
                    &item.context,
                    item.eph[..].try_into().unwrap(),
                )
                .unwrap()
                .to_vec()
            })
            .collect()
    }
}

/// What every device reaches.
#[derive(Default)]
pub struct Shared {
    /// Every account's folder of this app in Files: (account, path) -> bytes.
    pub files: BTreeMap<(String, String), Vec<u8>>,
    /// What Profiles holds: account -> the name it shows.
    pub names: BTreeMap<String, String>,
    /// What each device keeps for the plugin, by the device's name.
    pub devices: BTreeMap<String, Store>,
    /// What was asked of the world, in order: "read <account> <path>",
    /// "write <account> <path>", "get <table>", "apply <table>".
    pub log: Vec<String>,
}

/// A request of the plugin's that is held back: what it is answered was fixed when it was made.
type Parked = (u64, Result<Vec<u8>, String>);

/// One device's host.
pub struct Host {
    pub user: String,
    device: String,
    world: Arc<Mutex<Shared>>,
    /// The events the plugin told its views: (name, packed arguments).
    events: Vec<(String, Vec<u8>)>,
    taken: usize,
    replies: BTreeMap<u64, Envelope>,
    next: u64,
    /// The vault is locked on this device: nothing is opened or sealed with the person's keys.
    pub locked: bool,
    /// ONCE: the next request the plugin makes of this (whom, method) is not answered until `release`.
    pub park: Option<(&'static str, &'static str)>,
    /// ONCE: the next read of a file (anybody's) whose path begins so is not answered until `release`.
    pub park_read: Option<&'static str>,
    parked: Vec<Parked>,
    /// WHILE IT IS SET: every request the plugin makes of this (whom, method) fails, and the world's log
    /// says "fail <whom> <method>" for each.
    pub failing: Option<(&'static str, &'static str)>,
    /// ONCE: done to what the device keeps just before the plugin's next write to it is applied (another page
    /// of the person's on this device wrote meanwhile).
    #[allow(clippy::type_complexity)]
    pub meanwhile: Option<Box<dyn FnOnce(&mut Store) + Send>>,
    /// THE LIVE QUERIES that are open (`open`), the items each was answered with and not yet taken
    /// (`items`), and why one ended.
    streams: BTreeSet<u64>,
    items: BTreeMap<u64, Vec<Live>>,
    pub ended: BTreeMap<u64, String>,
}

impl Host {
    /// The plugin as new on the device, nobody signed in yet.
    fn start(user: &str, device: &str, world: Arc<Mutex<Shared>>) -> Host {
        broker::reset();
        broker::set_now(START_MS);
        Host {
            user: user.to_string(),
            device: device.to_string(),
            world,
            events: Vec::new(),
            taken: 0,
            replies: BTreeMap::new(),
            next: 10,
            locked: false,
            park: None,
            park_read: None,
            parked: Vec::new(),
            failing: None,
            meanwhile: None,
            streams: BTreeSet::new(),
            items: BTreeMap::new(),
            ended: BTreeMap::new(),
        }
    }

    /// An account is signed in to this instance: the broker's `login`.
    pub fn sign_in(&mut self, user: &str) {
        self.user = user.to_string();
        broker::login(plugin, user, APP, CHAIN_HEX);
        self.serve();
    }

    fn key_of(&self, account: &str) -> KeyOf {
        let person = Vault::of(account);
        KeyOf {
            account: account.to_string(),
            app: APP.to_string(),
            state: key_state::KEY,
            key: person.receiver_key().to_vec(),
            kind: key_kind::FIRST_CONTACT,
            first_contact: person.published(),
            ..KeyOf::default()
        }
    }

    /// What the world answers a request of the plugin's.
    fn answer(&mut self, envelope: &Envelope) -> Result<Vec<u8>, String> {
        let user = self.user.clone();
        let locked = || Err("vault-locked: your vault is locked on this device".to_string());
        let mut world = self.world.lock().unwrap();
        let body = &envelope.body;
        Ok(match (envelope.to.as_str(), envelope.method.as_str()) {
            ("ipfs", "app_usage" | "app_request") => psio::to_pssz(&ipfs_client_api::apps::Usage {
                granted: true,
                quota: 16 * 1024 * 1024,
                used: 0,
            }),
            ("ipfs", "app_read") => {
                let (path,): (String,) = psio::from_pssz(body).unwrap();
                world.log.push(format!("read {user} {path}"));
                psio::to_pssz(&world.files.get(&(user, path)).cloned())
            }
            ("ipfs", "app_read_of") => {
                let (account, path): (String, String) = psio::from_pssz(body).unwrap();
                world.log.push(format!("read {account} {path}"));
                psio::to_pssz(&world.files.get(&(account, path)).cloned())
            }
            ("ipfs", "app_write") => {
                let (path, bytes): (String, Vec<u8>) = psio::from_pssz(body).unwrap();
                world.log.push(format!("write {user} {path}"));
                world.files.insert((user, path), bytes);
                Vec::new()
            }
            ("ipfs", "app_remove") => {
                let (path,): (String,) = psio::from_pssz(body).unwrap();
                world.files.remove(&(user, path));
                Vec::new()
            }
            ("key-roots", "key_of") => {
                let (account, app): (String, String) = psio::from_pssz(body).unwrap();
                assert_eq!(app, APP, "a key in another app was asked for");
                psio::to_pssz(&self.key_of(&account))
            }
            ("profiles", "profiles") => {
                let (accounts,): (Vec<String>,) = psio::from_pssz(body).unwrap();
                let found: Vec<profiles_client_api::Profile> = accounts
                    .into_iter()
                    .map(|account| profiles_client_api::Profile {
                        display_name: world.names.get(&account).cloned().unwrap_or_default(),
                        account,
                        ..Default::default()
                    })
                    .collect();
                psio::to_pssz(&found)
            }
            (HOST, "app_publish") => psio::to_pssz(&0u8),
            (HOST, "app_pub") => {
                if self.locked {
                    return locked();
                }
                let a: args::app_pub = psio::from_pssz(body).unwrap();
                psio::to_pssz(&Vault::of(&user).own_key(&a.label).to_vec())
            }
            (HOST, "app_decap") => {
                if self.locked {
                    return locked();
                }
                let a: args::app_decap = psio::from_pssz(body).unwrap();
                psio::to_pssz(&Vault::of(&user).decap(&a.key, &a.items))
            }
            (HOST, "table_get") => {
                let a: args::table_get = psio::from_pssz(body).unwrap();
                world.log.push(format!("get {}", a.table));
                let store = world.devices.entry(self.device.clone()).or_default();
                psio::to_pssz(&store.get(&a.table, &a.key))
            }
            (HOST, "table_apply") => {
                let a: args::table_apply = psio::from_pssz(body).unwrap();
                for write in &a.writes {
                    world.log.push(format!("apply {}", write.table));
                }
                let store = world.devices.entry(self.device.clone()).or_default();
                if let Some(meanwhile) = self.meanwhile.take() {
                    meanwhile(store);
                }
                psio::to_pssz(&store.apply(&a.writes))
            }
            (to, method) => panic!("the plugin asked {to} for {method}"),
        })
    }

    /// Serves what the plugin asks until it rests.
    fn serve(&mut self) {
        for _ in 0..200_000 {
            let out = broker::sent();
            if out.is_empty() {
                return;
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
                if envelope.to == VIEWS {
                    self.events
                        .push((envelope.method.clone(), envelope.body.clone()));
                }
                if let Some(request) = envelope.in_reply_to {
                    self.replies.insert(request, envelope);
                    continue;
                }
                if envelope.request == 0 {
                    continue;
                }
                let id = envelope.request;
                if self.failing == Some((envelope.to.as_str(), envelope.method.as_str())) {
                    let asked = format!("fail {} {}", envelope.to, envelope.method);
                    self.world.lock().unwrap().log.push(asked);
                    self.reply(id, Err("it could not be read just now".to_string()));
                    continue;
                }
                let answer = self.answer(&envelope);
                if self.park == Some((envelope.to.as_str(), envelope.method.as_str())) {
                    self.park = None;
                    self.parked.push((id, answer));
                    continue;
                }
                let path = match (envelope.to.as_str(), envelope.method.as_str()) {
                    ("ipfs", "app_read") => psio::from_pssz::<(String,)>(&envelope.body)
                        .ok()
                        .map(|a| a.0),
                    ("ipfs", "app_read_of") => psio::from_pssz::<(String, String)>(&envelope.body)
                        .ok()
                        .map(|a| a.1),
                    _ => None,
                };
                if let (Some(start), Some(path)) = (self.park_read, path) {
                    if path.starts_with(start) {
                        self.park_read = None;
                        self.parked.push((id, answer));
                        continue;
                    }
                }
                self.reply(id, answer);
            }
        }
        panic!("the plugin never came to rest");
    }

    fn reply(&self, id: u64, answer: Result<Vec<u8>, String>) {
        match answer {
            Ok(body) => broker::reply(plugin, id, OK, body),
            Err(why) => broker::reply(plugin, id, ERROR, psio::to_pssz(&why)),
        }
    }

    /// Everything that was held back is answered now, as it would have been then.
    pub fn release(&mut self) {
        for (id, answer) in std::mem::take(&mut self.parked) {
            self.reply(id, answer);
        }
        self.serve();
    }

    /// The request that was held back first is answered now, as it would have been then.
    pub fn release_first(&mut self) {
        let (id, answer) = self.parked.remove(0);
        self.reply(id, answer);
        self.serve();
    }

    /// The request that was held back first FAILS now: what it asked for could not be read.
    pub fn fail_first(&mut self) {
        let (id, _) = self.parked.remove(0);
        self.reply(id, Err("it could not be read just now".to_string()));
        self.serve();
    }

    /// A call from `from`, on a chain of requests a view of `origin` started, begins: its number.
    pub fn begin_from(&mut self, origin: &str, from: &str, method: &str, body: Vec<u8>) -> u64 {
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

    /// A call of the app's own page begins.
    pub fn begin(&mut self, method: &str, body: Vec<u8>) -> u64 {
        self.begin_from(APP, VIEW, method, body)
    }

    /// The answer to a call, if the plugin has given one: the packed result, or the failure's words.
    pub fn answered(&mut self, request: u64) -> Option<Result<Vec<u8>, String>> {
        self.replies.remove(&request).map(|reply| {
            if reply.method == OK {
                Ok(reply.body)
            } else {
                Err(psio::from_pssz::<String>(&reply.body).unwrap())
            }
        })
    }

    /// A call of the app's own page, to its answer.
    pub fn raw(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        let request = self.begin(method, body);
        self.answered(request)
            .unwrap_or_else(|| panic!("{method} was not answered"))
    }

    /// The events the plugin told its views since this was last asked.
    pub fn take_events(&mut self) -> Vec<(String, Vec<u8>)> {
        let new = self.events[self.taken..].to_vec();
        self.taken = self.events.len();
        new
    }

    /// A LIVE QUERY of `from` (on a chain of requests a view of `origin` started) is opened: its number.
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
        self.serve();
        request
    }

    /// The items the live query `request` was answered with since this was last asked.
    pub fn items(&mut self, request: u64) -> Vec<Live> {
        self.serve();
        self.items.remove(&request).unwrap_or_default()
    }

    /// The asker lets go of the live query, or of a call it began (`begin`).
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

type Job = Box<dyn FnOnce(&mut Host) + Send>;

/// One device: an instance of the plugin and its host, on a thread of its own.
pub struct Peer {
    pub user: String,
    jobs: Option<Sender<Job>>,
    thread: Option<JoinHandle<()>>,
}

impl Peer {
    /// The plugin is started on the device and `user` is signed in. `before`: what is so of the device
    /// before anybody is signed in (its vault is locked, a request will not be answered at once).
    fn start(
        world: &Arc<Mutex<Shared>>,
        user: &str,
        device: &str,
        before: impl FnOnce(&mut Host) + Send + 'static,
    ) -> Peer {
        let (jobs, todo) = channel::<Job>();
        let (world, name, device) = (world.clone(), user.to_string(), device.to_string());
        let (ready, started) = channel();
        let thread = std::thread::Builder::new()
            .name(device.clone())
            .spawn(move || {
                let mut host = Host::start(&name, &device, world);
                before(&mut host);
                host.sign_in(&name);
                let _ = ready.send(());
                for job in todo {
                    job(&mut host);
                }
            })
            .unwrap();
        started
            .recv()
            .unwrap_or_else(|_| panic!("{user}'s device did not start"));
        Peer {
            user: user.to_string(),
            jobs: Some(jobs),
            thread: Some(thread),
        }
    }

    /// Runs `job` on the device's thread, with its host.
    pub fn on<R: Send + 'static>(&self, job: impl FnOnce(&mut Host) -> R + Send + 'static) -> R {
        let (done, result) = channel();
        self.jobs
            .as_ref()
            .unwrap()
            .send(Box::new(move |host| {
                let _ = done.send(job(host));
            }))
            .expect("the device is running");
        result
            .recv()
            .unwrap_or_else(|_| panic!("{}'s device panicked", self.user))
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

    /// This device's clock says `ms`.
    pub fn clock(&self, ms: u64) {
        self.on(move |_| broker::set_now(ms));
    }

    pub fn create_team(&self, name: &str) -> String {
        self.call("create_team", (name.to_string(),))
    }
    pub fn create_channel(&self, team: &str, name: &str) -> String {
        self.call(
            "create_channel",
            (team.to_string(), name.to_string(), String::new(), 0u32),
        )
    }
    pub fn invite(&self, team: &str, account: &str) {
        let _: String = self.call("invite", (team.to_string(), account.to_string()));
    }
    pub fn join(&self, inviter: &str) -> String {
        self.call("join", (inviter.to_string(),))
    }
    pub fn teams(&self) -> Vec<TeamRef> {
        self.call("teams", ())
    }
    pub fn team(&self, team: &str) -> Team {
        self.call::<_, Option<Team>>("team", (team.to_string(),))
            .expect("the person is in the team")
    }
    pub fn refresh(&self, team: &str) -> bool {
        self.call("refresh", (team.to_string(),))
    }
    pub fn names(&self, team: &str) -> bool {
        self.call("names", (team.to_string(),))
    }
    pub fn lines(&self, team: &str, conversation: &str) -> Vec<Line> {
        self.call("lines", (team.to_string(), conversation.to_string()))
    }
    pub fn unread(&self, team: &str) -> Vec<Unread> {
        self.call("unread", (team.to_string(),))
    }
    pub fn mark_read(&self, team: &str, conversation: &str, line: &str) -> bool {
        self.call(
            "mark_read",
            (team.to_string(), conversation.to_string(), line.to_string()),
        )
    }
    /// How long a conversation keeps its messages is changed, at the time this device's clock is set to.
    pub fn set_history(&self, at_ms: u64, team: &str, conversation: &str, days: u32) {
        self.clock(at_ms);
        let _: String = self.call(
            "set_history",
            (team.to_string(), conversation.to_string(), days),
        );
    }
    /// A teammate's open page said "I wrote something": whether the note was taken.
    pub fn heard(&self, from: &str) -> bool {
        use psibase_client_plugin::message::Messages;
        let note =
            teams_client_plugin::api::TeamsWire::Wrote(teams_client_plugin::api::Wrote { v: 1 })
                .pack()
                .unwrap();
        self.call("heard", (from.to_string(), note))
    }

    /// Writes a message at the time this device's clock is set to: the message as the conversation holds it.
    pub fn write(&self, at_ms: u64, team: &str, conversation: &str, message: NewMessage) -> Line {
        self.clock(at_ms);
        let id: String = self.call(
            "send",
            (team.to_string(), conversation.to_string(), message),
        );
        self.call::<_, Option<teams_client_plugin::api::Thread>>(
            "thread",
            (team.to_string(), conversation.to_string(), id),
        )
        .expect("what was sent is there")
        .root
    }

    /// The events the plugin told its views since this was last asked.
    pub fn take_events(&self) -> Vec<(String, Vec<u8>)> {
        self.on(|host| host.take_events())
    }

    /// The app's own page opens a live query: its number.
    pub fn open(&self, query: Vec<u8>) -> u64 {
        self.on(move |host| host.open(APP, VIEW, query))
    }

    /// The items a live query was answered with since this was last asked.
    pub fn items(&self, request: u64) -> Vec<Live> {
        self.on(move |host| host.items(request))
    }

    /// Why a live query ended, if it has.
    pub fn ended(&self, request: u64) -> Option<String> {
        self.on(move |host| host.ended.get(&request).cloned())
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        drop(self.jobs.take());
        if let Some(thread) = self.thread.take() {
            // (A device that panicked has said so to whoever asked it.)
            let _ = thread.join();
        }
    }
}

/// Words, and nothing else.
pub fn says(words: &str) -> NewMessage {
    NewMessage {
        text: words.to_string(),
        ..NewMessage::default()
    }
}

/// Words that mention these accounts.
pub fn mentioning(words: &str, accounts: &[&str]) -> NewMessage {
    NewMessage {
        mentions: accounts.iter().map(|a| a.to_string()).collect(),
        ..says(words)
    }
}

// The person's own record as the plugin stores it (`own`): what a test needs of it to hold a team's secret.
#[derive(psio::PsszPack, psio::PsszUnpack)]
struct Boxed {
    kind: u8,
    key: Vec<u8>,
    sealed: Vec<u8>,
}
#[derive(psio::PsszPack, psio::PsszUnpack)]
struct Joined {
    id: String,
    name: String,
    secret: Vec<u8>,
    members: Vec<String>,
}
#[derive(psio::PsszPack, psio::PsszUnpack)]
struct Own {
    v: u32,
    teams: Vec<Joined>,
    saved: Vec<String>,
}
// What a person wrote to one teammate, as the plugin stores it (`d/<team>/<peer>/<n>`).
#[derive(psio::PsszPack, psio::PsszUnpack)]
struct DirectFile {
    v: u32,
    for_peer: Boxed,
    for_me: Boxed,
    body: Vec<u8>,
}

pub struct World {
    shared: Arc<Mutex<Shared>>,
}

impl World {
    pub fn new() -> World {
        World {
            shared: Arc::new(Mutex::new(Shared::default())),
        }
    }

    pub fn shared<R>(&self, f: impl FnOnce(&mut Shared) -> R) -> R {
        f(&mut self.shared.lock().unwrap())
    }

    /// `user`'s device, with the plugin started on it and `user` signed in.
    pub fn device(&self, user: &str) -> Peer {
        Peer::start(&self.shared, user, user, |_| {})
    }

    /// Another page on the device named `device` (or the plugin started again there): it finds what the device keeps.
    pub fn device_named(&self, user: &str, device: &str) -> Peer {
        Peer::start(&self.shared, user, device, |_| {})
    }

    /// `user`'s device, started as `before` leaves it.
    pub fn device_with(&self, user: &str, before: impl FnOnce(&mut Host) + Send + 'static) -> Peer {
        Peer::start(&self.shared, user, user, before)
    }

    /// What the world was asked from the `from`th thing on.
    pub fn asked_since(&self, from: usize) -> Vec<String> {
        self.shared(|world| world.log[from..].to_vec())
    }

    /// How many things the world was asked so far.
    pub fn asked(&self) -> usize {
        self.shared(|world| world.log.len())
    }

    /// How often the world was asked something that begins so.
    pub fn count(&self, start: &str) -> usize {
        self.shared(|world| {
            world
                .log
                .iter()
                .filter(|line| line.starts_with(start))
                .count()
        })
    }

    /// A team's secret, from `member`'s own record: opened with their vault, as their plugin does.
    fn secret_of(&self, member: &str, team: &str) -> [u8; 32] {
        const OWN: &[u8] = b"teams/1/own";
        let bytes =
            self.shared(|world| world.files[&(member.to_string(), "own".to_string())].clone());
        let boxed: Boxed = psio::from_pssz(&bytes).unwrap();
        let (eph, rest) = keys::split_sealed(&boxed.sealed).unwrap();
        let secrets = Vault::of(member).decap(
            &AppKey::plain("enc"),
            &[DecapItem {
                eph: eph.to_vec(),
                context: OWN.to_vec(),
            }],
        );
        let own: Own = psio::from_pssz(&roots::open_box(&secrets[0], OWN, rest).unwrap()).unwrap();
        let joined = own.teams.into_iter().find(|t| t.id == team).unwrap();
        joined.secret[..].try_into().unwrap()
    }

    /// A PEN OF THE TEST'S: `member`'s file of the team (its first part; begun here where they have none) is
    /// changed by `change` and stored again, sealed as their plugin seals it. For what no plugin of this app
    /// writes: a message with an id or a time of the writer's choosing, a channel called anything.
    pub fn rewrite(&self, member: &str, team: &str, change: impl FnOnce(&mut Stored)) {
        let secret = self.secret_of(member, team);
        let place = (member.to_string(), format!("t/{team}/0"));
        let context = format!("teams/1/file/{team}/{member}/0");
        let mut stored = match self.shared(|world| world.files.get(&place).cloned()) {
            Some(sealed) => {
                let plain = teams_client_plugin::open_with(&secret, &context, &sealed).unwrap();
                psio::from_pssz::<Stored>(&plain).unwrap()
            }
            None => Stored {
                v: 1,
                ..Stored::default()
            },
        };
        change(&mut stored);
        let sealed =
            teams_client_plugin::seal_with(&secret, &[9u8; 32], &context, &psio::to_pssz(&stored))
                .unwrap();
        self.shared(|world| world.files.insert(place, sealed));
    }

    /// THE SAME PEN, for what `from` wrote to `to` alone (the file's first part, which `from`'s plugin
    /// began): its entries are changed by `change` and it is stored again under the same secret, in the
    /// same two boxes.
    pub fn rewrite_direct(
        &self,
        from: &str,
        to: &str,
        team: &str,
        change: impl FnOnce(&mut Vec<Entry>),
    ) {
        const KEY: &[u8] = b"teams/1/direct-key";
        let place = (from.to_string(), format!("d/{team}/{to}/0"));
        let context = format!("teams/1/direct/{team}/{from}/{to}/0");
        let bytes = self.shared(|world| world.files[&place].clone());
        let mut file: DirectFile = psio::from_pssz(&bytes).unwrap();
        let (eph, rest) = keys::split_sealed(&file.for_me.sealed).unwrap();
        let secrets = Vault::of(from).decap(
            &AppKey::plain("enc"),
            &[DecapItem {
                eph: eph.to_vec(),
                context: KEY.to_vec(),
            }],
        );
        let secret: [u8; 32] = roots::open_box(&secrets[0], KEY, rest).unwrap()[..]
            .try_into()
            .unwrap();
        let plain = teams_client_plugin::open_with(&secret, &context, &file.body).unwrap();
        let mut stored: StoredDirect = psio::from_pssz(&plain).unwrap();
        change(&mut stored.entries);
        file.body =
            teams_client_plugin::seal_with(&secret, &[9u8; 32], &context, &psio::to_pssz(&stored))
                .unwrap();
        self.shared(|world| world.files.insert(place, psio::to_pssz(&file)));
    }
}

/// A message as a member's file holds it, with the id and the time the test gives it.
pub fn entry(id: &str, conversation: &str, at_ms: u64, words: &str, mentions: &[&str]) -> Entry {
    Entry {
        id: id.to_string(),
        conv: conversation.to_string(),
        at_ms,
        kind: teams_client_plugin::fold::TEXT,
        text: words.to_string(),
        mentions: mentions.iter().map(|m| m.to_string()).collect(),
        ..Entry::default()
    }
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
        let schema = psio::graphql::GqlSchema::from_bytes(teams_client_plugin::api::live::SCHEMA)
            .expect("the published schema");
        let query = psio::graphql::Query::prepare(
            &schema,
            text,
            None,
            &psio::graphql::Variables::new(),
            None,
        )
        .unwrap_or_else(|why| panic!("{text}: {why:?}"));
        Prepared { schema, query }
    }

    /// The request's bytes, with these values of its parameters (JSON).
    pub fn request(&self, values: &str) -> Vec<u8> {
        let values = psio::graphql::variables_from_json(values)
            .unwrap_or_else(|why| panic!("{values}: {why:?}"));
        self.query
            .request(&self.schema, &values, None)
            .unwrap_or_else(|why| panic!("{why:?}"))
    }

    /// What an answer says, as the GraphQL response it is: JSON text.
    pub fn text(&self, answer: &[u8]) -> String {
        self.query
            .response_json(&self.schema, None, answer)
            .unwrap_or_else(|why| panic!("the answer is not one to this query: {why:?}"))
    }

    /// The same, read.
    pub fn read(&self, answer: &[u8]) -> psio::JsonValue {
        psio::from_json::<psio::JsonValue>(&self.text(answer)).expect("JSON")
    }
}
