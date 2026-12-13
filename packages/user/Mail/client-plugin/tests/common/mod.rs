//! ChainMail's plugin against a played host and a played chain: no node,
//! no broker, no browser.
//!
//! THE CHAIN ([`Chain`]) does what the service `mail` does with `send`,
//! `take`, `knock` and `answer` (the same checks; that the REAL service
//! makes them is `service/src/tests.rs`), keeps the key-roots directory,
//! and answers the plugin's queries as its host would.
//!
//! THE VAULT is played with the private side of the same derivation
//! (`psibase_app_keys`): an account's passkey secret here is a hash of its
//! name, its roots are published from it (or not: an account with no
//! roots), and `app_decap` / `app_sign` answer for the app `mail` only.
//!
//! A DEVICE ([`Peer`]) is one instance of the plugin with a host of its
//! own, on a thread of its own (the runtime keeps an instance in
//! thread-local state).

#![allow(dead_code)]

use mail_client_plugin::__dispatcher as plugin;
use psibase_app_keys as app_keys;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK, VIEWS};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

pub const VIEW: &str = "mail/view";
pub const CHAIN_ID: [u8; 32] = [0xc0; 32];
pub const START_MS: u64 = 1_800_000_000_000;

pub fn chain_hex() -> String {
    CHAIN_ID.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn account(name: &str) -> u64 {
    psibase::AccountNumber::from_exact(name).unwrap().value
}

pub fn name(account: u64) -> String {
    psibase::AccountNumber::new(account).to_string()
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    app_keys::sha256(bytes)
}

/// The secret a passkey gives the vault, in these tests.
pub fn passkey(user: &str, generation: u8) -> [u8; 32] {
    sha256(format!("test passkey/{user}/{generation}").as_bytes())
}

fn root(user: &str, generation: u8, kind: u8) -> app_keys::Xprv {
    app_keys::root_private(&passkey(user, generation), &CHAIN_ID, account(user), kind).unwrap()
}

fn scope(user: &str) -> app_keys::Scope {
    app_keys::Scope { chain_id: CHAIN_ID, account: account(user), app: account("mail") }
}

#[derive(Debug, Clone)]
pub struct Kept {
    pub id: u64,
    pub from: String,
    pub to: Vec<String>,
    pub cid: Vec<u8>,
    pub body: Vec<u8>,
    pub expires: u32,
}

#[derive(Debug, Clone, Default)]
pub struct Chain {
    pub accounts: BTreeSet<String>,
    /// account -> (version, the passkey generation the roots were made from)
    pub roots: BTreeMap<String, (u32, u8)>,
    pub mails: BTreeMap<u64, Kept>,
    pub last: u64,
    /// (to, from)
    pub knocks: BTreeSet<(String, String)>,
    /// The transactions applied: who signed, the actions' names.
    pub applied: Vec<(String, Vec<String>)>,
    pub refuse_next: Option<String>,
    /// The bytes a query for a body answers instead of the kept ones (a node that lies).
    pub lie: BTreeMap<u64, Vec<u8>>,
    pub queries: Vec<(String, String)>,
    /// Files: (account, path under its folder for this app) -> bytes. Each write is a transaction of the account's.
    pub files: BTreeMap<(String, String), Vec<u8>>,
    /// The quota each account gave ChainMail in its Files (none: no grant).
    pub quotas: BTreeMap<String, u64>,
    /// What the person will answer Files' question: a quota (0: what was asked for), or no. None: nobody answered yet.
    pub answers: BTreeMap<String, Option<u64>>,
    /// What Files was asked for: (account, bytes).
    pub asked: Vec<(String, u64)>,
    /// How many writes reached Files (each would have been a transaction).
    pub writes: u32,
}

pub type Shared = Arc<Mutex<Chain>>;

pub fn chain(with_roots: &[&str], without: &[&str]) -> Shared {
    let mut chain = Chain::default();
    for user in with_roots {
        chain.accounts.insert(user.to_string());
        chain.roots.insert(user.to_string(), (1, 0));
    }
    for user in without {
        chain.accounts.insert(user.to_string());
    }
    Arc::new(Mutex::new(chain))
}

impl Chain {
    fn act(&mut self, sender: &str, action: &Action, now: u32) -> Result<(), String> {
        match action.method.as_str() {
            "send" => {
                let (to, host, cid, ttl, body): (Vec<u64>, String, Vec<u8>, u32, Vec<u8>) = psio::from_pssz(&action.data).map_err(|e| e.to_string())?;
                if to.is_empty() || to.len() > 32 {
                    return Err("a message has 1 to 32 readers".into());
                }
                if body.is_empty() || body.len() > 65536 {
                    return Err("a body is 1 to 65536 bytes".into());
                }
                if !(3600..=365 * 86400).contains(&ttl) {
                    return Err("a message is kept an hour to a year".into());
                }
                if cid != sha256(&body) {
                    return Err("the content id is not the body's".into());
                }
                let to: Vec<String> = to.into_iter().map(name).collect();
                if to.iter().any(|account| !self.accounts.contains(account)) {
                    return Err("a reader is no account".into());
                }
                assert!(host.is_empty());
                self.last += 1;
                self.mails.insert(self.last, Kept { id: self.last, from: sender.to_string(), to, cid, body, expires: now + ttl });
            }
            "take" => {
                let (ids,): (Vec<u64>,) = psio::from_pssz(&action.data).map_err(|e| e.to_string())?;
                for id in ids {
                    if let Some(kept) = self.mails.get_mut(&id) {
                        kept.to.retain(|reader| reader != sender);
                        if kept.to.is_empty() {
                            self.mails.remove(&id);
                        }
                    }
                }
            }
            "knock" => {
                let (to,): (u64,) = psio::from_pssz(&action.data).map_err(|e| e.to_string())?;
                if !self.accounts.contains(&name(to)) {
                    return Err("no such account".into());
                }
                self.knocks.insert((name(to), sender.to_string()));
            }
            "answer" => {
                let (from,): (Vec<u64>,) = psio::from_pssz(&action.data).map_err(|e| e.to_string())?;
                for from in from {
                    self.knocks.remove(&(sender.to_string(), name(from)));
                }
            }
            other => return Err(format!("no action {other}")),
        }
        Ok(())
    }

    pub fn apply(&mut self, sender: &str, actions: &[Action], now: u32) -> Result<(), String> {
        if let Some(why) = self.refuse_next.take() {
            return Err(why);
        }
        let before = self.clone();
        for action in actions {
            if let Err(why) = self.act(sender, action, now) {
                *self = before;
                return Err(why);
            }
        }
        self.applied.push((sender.to_string(), actions.iter().map(|a| a.method.clone()).collect()));
        Ok(())
    }

    pub fn applied_by(&self, user: &str) -> Vec<Vec<String>> {
        self.applied.iter().filter(|(sender, _)| sender == user).map(|(_, methods)| methods.clone()).collect()
    }

    pub fn inbox(&self, user: &str) -> Vec<u64> {
        self.mails.values().filter(|kept| kept.to.iter().any(|to| to == user)).map(|kept| kept.id).collect()
    }

    fn quoted(text: &str, after: &str) -> Option<String> {
        let rest = &text[text.find(after)? + after.len()..];
        Some(rest[..rest.find('"')?].to_string())
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn answer(&mut self, user: &str, query: &str, now: u32) -> String {
        self.queries.push((user.to_string(), query.to_string()));
        if query.contains("inbox(user: ") {
            assert_eq!(Self::quoted(query, "inbox(user: \"").unwrap(), user);
            let after = Self::quoted(query, "after: \"").map_or(0, |cursor| cursor.parse::<u64>().unwrap());
            let mine: Vec<&Kept> = self.mails.values().filter(|kept| kept.id > after && kept.to.iter().any(|to| to == user)).collect();
            let page: Vec<&Kept> = mine.iter().copied().take(50).collect();
            let edges: Vec<String> = page
                .iter()
                .map(|kept| format!("{{\"node\":{{\"id\":{},\"from\":\"{}\",\"host\":\"\",\"cid\":\"{}\",\"size\":{},\"sent\":1,\"expires\":{}}}}}", kept.id, kept.from, Self::hex(&kept.cid), kept.body.len(), kept.expires))
                .collect();
            let end = page.last().map_or("null".to_string(), |kept| format!("\"{}\"", kept.id));
            return format!("{{\"data\":{{\"inbox\":{{\"edges\":[{}],\"pageInfo\":{{\"hasNextPage\":{},\"endCursor\":{end}}}}}}}}}", edges.join(","), mine.len() > page.len());
        }
        if query.contains("body(user: ") {
            assert_eq!(Self::quoted(query, "body(user: \"").unwrap(), user);
            let id: u64 = query[query.find("id: ").unwrap() + 4..].split(')').next().unwrap().parse().unwrap();
            let found = self.mails.get(&id).filter(|kept| kept.expires > now && (kept.from == user || kept.to.iter().any(|to| to == user)));
            let body = found.map(|kept| self.lie.get(&id).unwrap_or(&kept.body));
            return format!("{{\"data\":{{\"body\":{}}}}}", body.map_or("null".to_string(), |body| format!("\"{}\"", Self::hex(body))));
        }
        if query.contains("knocks(user: ") {
            let rows: Vec<String> = self.knocks.iter().filter(|(to, _)| to == user).map(|(to, from)| format!("{{\"from\":\"{from}\",\"to\":\"{to}\",\"at\":1}}")).collect();
            return format!("{{\"data\":{{\"knocks\":[{}]}}}}", rows.join(","));
        }
        panic!("the plugin asked its service: {query}");
    }
}

pub struct Host {
    pub user: String,
    pub chain: Shared,
    pub store: Store,
    /// The passkey of this device: its generation (another than the roots': another passkey).
    pub generation: u8,
    /// The vault is open.
    pub vault_open: bool,
    pub events: Vec<(String, Vec<u8>)>,
    serving: u64,
    pub profiles: BTreeMap<String, String>,
    pub contacts: BTreeMap<String, String>,
    pub contacts_asked: usize,
    /// How many items the vault was asked to decapsulate and to sign.
    pub decaps: usize,
    pub signs: usize,
    /// The contexts the vault was asked the account's own secret for (`app_secret`), in order.
    pub secrets: Vec<Vec<u8>>,
    next: u64,
}

impl Host {
    pub fn start(user: &str, chain: Shared, store: Store, generation: u8) -> Host {
        broker::reset();
        broker::set_now(START_MS);
        let mut host = Host { user: user.to_string(), chain, store, generation, vault_open: true, events: Vec::new(), serving: 0, profiles: BTreeMap::new(), contacts: BTreeMap::new(), contacts_asked: 0, decaps: 0, signs: 0, secrets: Vec::new(), next: 10 };
        broker::login(plugin, user, "mail", &chain_hex());
        host.serve(None);
        host
    }

    fn now_s() -> u32 {
        (psibase_client_plugin::now_ms() / 1000) as u32
    }

    fn vault(&mut self, expected: &[u8], kind: u8) -> Result<[u8; 32], String> {
        if !self.vault_open {
            return Err("vault-locked: the vault is not open on this device".to_string());
        }
        let root = root(&self.user, self.generation, kind);
        let public = app_keys::app_public(&root.public().unwrap(), account("mail")).unwrap();
        if !expected.is_empty() && expected != public {
            return Err("other-passkey: this device's passkey is not the one the account's keys were made with".to_string());
        }
        Ok(app_keys::app_private(&root, account("mail")).unwrap())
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
                    self.events.push((envelope.method.clone(), envelope.body.clone()));
                }
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let id = envelope.request;
                let fail = |words: String| broker::reply(plugin, id, ERROR, psio::to_pssz(&words));
                match envelope.to.as_str() {
                    "key-roots" => {
                        assert_eq!(envelope.method, "roots_of");
                        let (accounts,): (Vec<String>,) = psio::from_pssz(&envelope.body).unwrap();
                        assert!(accounts.len() <= 64);
                        let chain = self.chain.lock().unwrap();
                        let entries: Vec<key_roots_client_api::Entry> = accounts
                            .iter()
                            .map(|a| match (chain.accounts.contains(a), chain.roots.get(a)) {
                                (false, _) => key_roots_client_api::Entry { account: a.clone(), state: 3, ..Default::default() },
                                (true, None) => key_roots_client_api::Entry { account: a.clone(), state: 2, ..Default::default() },
                                (true, Some((version, generation))) => key_roots_client_api::Entry {
                                    account: a.clone(),
                                    state: 1,
                                    version: *version,
                                    suite: app_keys::SUITE,
                                    enc_root: root(a, *generation, app_keys::KIND_ENC).public().unwrap().encode().to_vec(),
                                    sig_root: root(a, *generation, app_keys::KIND_SIG).public().unwrap().encode().to_vec(),
                                },
                            })
                            .collect();
                        broker::reply(plugin, id, OK, psio::to_pssz(&entries));
                        continue;
                    }
                    "profiles" => {
                        let (accounts,): (Vec<String>,) = psio::from_pssz(&envelope.body).unwrap();
                        let said: Vec<profiles_client_api::Profile> = accounts.iter().map(|a| profiles_client_api::Profile { account: a.clone(), display_name: self.profiles.get(a).cloned().unwrap_or_default(), bio: String::new(), avatar: String::new() }).collect();
                        broker::reply(plugin, id, OK, psio::to_pssz(&said));
                        continue;
                    }
                    "ipfs" => {
                        let mut chain = self.chain.lock().unwrap();
                        match envelope.method.as_str() {
                            "app_usage" | "app_request" => {
                                let used: u64 = chain.files.iter().filter(|((owner, _), _)| *owner == self.user).map(|(_, bytes)| bytes.len() as u64).sum();
                                if envelope.method == "app_request" && !chain.quotas.contains_key(&self.user) {
                                    let (_, bytes): (u8, u64) = psio::from_pssz(&envelope.body).unwrap();
                                    chain.asked.push((self.user.clone(), bytes));
                                    match chain.answers.remove(&self.user) {
                                        // (The person may give another number than was asked for.)
                                        Some(Some(given)) => drop(chain.quotas.insert(self.user.clone(), if given == 0 { bytes } else { given })),
                                        Some(None) => {
                                            broker::reply(plugin, id, ERROR, psio::to_pssz(&"declined: you did not let mail keep files for you".to_string()));
                                            continue;
                                        }
                                        None => {
                                            broker::reply(plugin, id, ERROR, psio::to_pssz(&"needs-user: ipfs grant-mail: whether mail may keep files for you is yours to decide, in Files".to_string()));
                                            continue;
                                        }
                                    }
                                }
                                let quota = chain.quotas.get(&self.user).copied();
                                broker::reply(plugin, id, OK, psio::to_pssz(&ipfs_client_api::apps::Usage { granted: quota.is_some(), quota: quota.unwrap_or(0), used }));
                            }
                            "app_write" => {
                                let (path, bytes): (String, Vec<u8>) = psio::from_pssz(&envelope.body).unwrap();
                                assert!(bytes.len() <= 1 << 20, "a file of an app's folder is at most 1 MiB");
                                let used: u64 = chain.files.iter().filter(|((owner, _), _)| *owner == self.user).map(|(_, bytes)| bytes.len() as u64).sum();
                                chain.writes += 1;
                                // (As the service does: refused where the folder would hold more than the quota.)
                                match chain.quotas.get(&self.user) {
                                    None => {
                                        broker::reply(plugin, id, ERROR, psio::to_pssz(&"Transaction error: service 'ipfs' aborted with message: that app has no grant to store in your files".to_string()));
                                        continue;
                                    }
                                    Some(quota) if used + bytes.len() as u64 > *quota => {
                                        broker::reply(plugin, id, ERROR, psio::to_pssz(&"Transaction error: service 'ipfs' aborted with message: that would take the app's folder over the quota you gave it".to_string()));
                                        continue;
                                    }
                                    _ => {}
                                }
                                chain.files.insert((self.user.clone(), path), bytes);
                                chain.applied.push((self.user.clone(), vec!["files".to_string()]));
                                broker::reply(plugin, id, OK, Vec::new());
                            }
                            "app_read" => {
                                let (path,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                                broker::reply(plugin, id, OK, psio::to_pssz(&chain.files.get(&(self.user.clone(), path)).cloned()));
                            }
                            "app_read_of" => {
                                let (account, path): (String, String) = psio::from_pssz(&envelope.body).unwrap();
                                broker::reply(plugin, id, OK, psio::to_pssz(&chain.files.get(&(account, path)).cloned()));
                            }
                            other => panic!("the plugin asked Files for {other}"),
                        }
                        continue;
                    }
                    "contacts" => {
                        assert_eq!(envelope.method, "resolve");
                        self.contacts_asked += 1;
                        let (text,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                        broker::reply(plugin, id, OK, psio::to_pssz(&self.contacts.get(&text).cloned()));
                        continue;
                    }
                    _ => {}
                }
                assert_eq!(envelope.to, HOST, "the plugin sent a request to {}", envelope.to);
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
                        psio::to_pssz(&self.chain.lock().unwrap().answer(&self.user, &query, Self::now_s()).into_bytes())
                    }
                    "submit" => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        // A transaction is signed only for a call of the page.
                        if self.serving == 0 {
                            fail("host: no page asked for this transaction".to_string());
                            continue;
                        }
                        match self.chain.lock().unwrap().apply(&self.user, &a.actions, Self::now_s()) {
                            Ok(()) => broker::reply(plugin, id, OK, psio::to_pssz(&Applied { id: "00".to_string(), block: None })),
                            Err(why) => fail(format!("chain: service 'mail' aborted with message: {why}")),
                        }
                        continue;
                    }
                    "app_decap" => {
                        let a: args::app_decap = psio::from_pssz(&envelope.body).unwrap();
                        self.decaps += a.items.len();
                        match self.vault(&a.expected, app_keys::KIND_ENC) {
                            Err(why) => {
                                fail(why);
                                continue;
                            }
                            Ok(secret) => {
                                let scope = scope(&self.user);
                                let out: Vec<Vec<u8>> = a.items.iter().map(|item| app_keys::decapsulate(&secret, &scope, &item.context, item.eph.as_slice().try_into().unwrap()).unwrap().to_vec()).collect();
                                psio::to_pssz(&out)
                            }
                        }
                    }
                    "app_secret" => {
                        let a: args::app_secret = psio::from_pssz(&envelope.body).unwrap();
                        self.secrets.push(a.context.clone());
                        // (The vault checks the key the plugin expects, then makes the secret from the root.)
                        match self.vault(&a.expected, app_keys::KIND_ENC) {
                            Err(why) => {
                                fail(why);
                                continue;
                            }
                            Ok(_) => {
                                let root = root(&self.user, self.generation, app_keys::KIND_ENC);
                                psio::to_pssz(&app_keys::app_secret(&root, &scope(&self.user), &a.context).unwrap().to_vec())
                            }
                        }
                    }
                    "app_sign" => {
                        let a: args::app_sign = psio::from_pssz(&envelope.body).unwrap();
                        self.signs += a.items.len();
                        match self.vault(&a.expected, app_keys::KIND_SIG) {
                            Err(why) => {
                                fail(why);
                                continue;
                            }
                            Ok(secret) => {
                                let scope = scope(&self.user);
                                let out: Vec<Vec<u8>> = a.items.iter().map(|item| app_keys::sign_for(&secret, &scope, &item.context, item.digest.as_slice().try_into().unwrap()).unwrap().to_vec()).collect();
                                psio::to_pssz(&out)
                            }
                        }
                    }
                    "sleep" => {
                        let a: args::sleep = psio::from_pssz(&envelope.body).unwrap();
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

    fn raw_as(&mut self, origin: &str, from: &str, method: &str, body: Vec<u8>, page: bool) -> Result<Vec<u8>, String> {
        self.next += 1;
        broker::advance(1);
        let request = self.next;
        self.serving = if page { request } else { 0 };
        rt::deliver(Envelope { instance: rt::instance(), request, from: from.to_string(), origin: Some(origin.to_string()), method: method.to_string(), body, ..Envelope::default() }, plugin);
        let reply = self.serve(Some(request)).expect("an answer");
        self.serving = 0;
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    /// A request of the app's own page.
    pub fn raw(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.raw_as("mail", VIEW, method, body, true)
    }

    /// A request of somebody else.
    pub fn raw_from(&mut self, origin: &str, from: &str, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.raw_as(origin, from, method, body, false)
    }

    pub fn wait(&mut self, ms: u64) {
        broker::advance(ms);
    }

    pub fn heard(&self, event: &str) -> usize {
        self.events.iter().filter(|(name, _)| name == event).count()
    }
}

type Job = Box<dyn FnOnce(&mut Host) + Send>;

/// One device: an instance of the plugin and its host, on a thread of its own.
pub struct Peer {
    pub user: String,
    jobs: Option<Sender<Job>>,
    thread: Option<JoinHandle<Store>>,
}

impl Peer {
    pub fn start(chain: &Shared, user: &str) -> Peer {
        Peer::start_with(chain, user, Store::default(), 0)
    }

    /// A device with what a host kept (`stop`), or with another passkey (`generation`).
    pub fn start_with(chain: &Shared, user: &str, store: Store, generation: u8) -> Peer {
        let (jobs, todo) = channel::<Job>();
        let (chain, name) = (chain.clone(), user.to_string());
        let thread = std::thread::Builder::new()
            .name(user.to_string())
            .spawn(move || {
                let mut host = Host::start(&name, chain, store, generation);
                for job in todo {
                    job(&mut host);
                }
                host.store
            })
            .unwrap();
        Peer { user: user.to_string(), jobs: Some(jobs), thread: Some(thread) }
    }

    pub fn on<R: Send + 'static>(&self, job: impl FnOnce(&mut Host) -> R + Send + 'static) -> R {
        let (answer, wait) = channel();
        self.jobs.as_ref().unwrap().send(Box::new(move |host| answer.send(job(host)).unwrap())).unwrap();
        wait.recv().expect("the device's thread failed")
    }

    /// A call of the page: the arguments as a tuple.
    pub fn call<A, R>(&self, method: &str, arguments: A) -> Result<R, String>
    where
        A: psio::pssz::PsszPack<psio::Pssz> + Send + 'static,
        R: psio::pssz::PsszUnpack<psio::Pssz> + psio::pssz::PsszPack<psio::Pssz> + Send + 'static,
    {
        let method = method.to_string();
        // (A method that returns nothing answers no bytes.)
        static NOTHING: std::sync::LazyLock<Vec<u8>> = std::sync::LazyLock::new(|| psio::to_pssz(&()));
        self.on(move |host| host.raw(&method, psio::to_pssz(&arguments)).map(|body| psio::from_pssz::<R>(&body).or_else(|_| psio::from_pssz::<R>(&NOTHING)).expect("the answer's type")))
    }

    /// The device is closed: what its host kept.
    pub fn stop(mut self) -> Store {
        self.jobs.take();
        self.thread.take().unwrap().join().unwrap()
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        self.jobs.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

// ---------------------------------------------------------- what a page does

pub use mail_client_plugin::api::{Attached, Compose, Folder, MessageView, Sent, Settings, Status, ThreadLine, ThreadView};
use psibase_client_plugin::{Connection, Page};

pub fn open(peer: &Peer) -> Status {
    peer.call("open", ()).unwrap()
}

pub fn sync(peer: &Peer) -> u32 {
    peer.call("sync", ()).unwrap()
}

pub fn mail(to: &[&str], subject: &str, body: &str) -> Compose {
    Compose { to: to.iter().map(|s| s.to_string()).collect(), subject: subject.to_string(), body: body.to_string(), ..Compose::default() }
}

pub fn send(peer: &Peer, message: Compose) -> Sent {
    peer.call("send", (message,)).unwrap()
}

pub fn threads(peer: &Peer, folder: &str, query: &str) -> Vec<ThreadLine> {
    let page: Connection<ThreadLine> = peer.call("threads", (folder.to_string(), query.to_string(), Page::first(100))).unwrap();
    page.edges.into_iter().map(|edge| edge.node).collect()
}

pub fn thread(peer: &Peer, id: &str) -> ThreadView {
    peer.call("thread", (id.to_string(),)).unwrap()
}

pub fn mark(peer: &Peer, ids: &[&str], what: &str, threads: bool) {
    peer.call::<_, ()>("mark", (ids.iter().map(|s| s.to_string()).collect::<Vec<_>>(), what.to_string(), threads)).unwrap()
}

pub fn folder(peer: &Peer, id: &str) -> Folder {
    peer.call::<_, Vec<Folder>>("folders", ()).unwrap().into_iter().find(|folder| folder.id == id).unwrap()
}

/// How long the sealed text of a body the chain keeps is.
pub fn sealed_text(body: &[u8]) -> usize {
    use mail_core::schema::{self, Carrier, MailWire};
    match schema::open(Carrier::Mailbox, body, true) {
        Ok((MailWire::Mail(sealed), _)) => sealed.text.len(),
        _ => panic!("what the chain keeps is no sealed mail"),
    }
}
