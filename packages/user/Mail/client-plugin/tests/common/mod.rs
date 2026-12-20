//! Two or three people with real keys, and a played world around Mail's
//! plugin: no node, no broker, no browser.
//!
//! A PERSON's vault is played with the same library the real vault uses
//! (`psibase_app_keys`, as `rust/psibase_vault/src/roots.rs` does it): the
//! account's master from a secret, its first-contact key (published), the
//! app's child of it (what a sender seals to), and the app's own plain key
//! `enc`. So a box is sealed and opened here by the code that seals and
//! opens it on a network.
//!
//! THE WORLD is what the plugin reaches through its host: the chain's
//! notices (the service `mail`), every account's app folder in Files, the
//! key directory's answer, the vault, and the device's table.

#![allow(dead_code)]

pub mod pen;

use key_roots_client_api::{self as roots, key_kind, key_state, KeyOf};
use mail_client_plugin::__dispatcher as plugin;
use psibase_app_keys as keys;
use psibase_client_plugin::envelope::{Envelope, CANCEL, HOST, NEXT, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{app_key, AppKey, Applied, DecapItem};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::names::AccountNumber;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use std::collections::{BTreeMap, BTreeSet};

pub const APP: &str = "mail";
pub const CHAIN_HEX: &str = "0707070707070707070707070707070707070707070707070707070707070707";
pub const CHAIN: [u8; 32] = [7u8; 32];

/// An account's number, from its name or from the text of its number.
pub fn number(name: &str) -> u64 {
    roots::number_of(name)
        .or_else(|| AccountNumber::from_text(name).map(|account| account.value))
        .unwrap()
}

/// A person's vault.
pub struct Person {
    pub name: String,
    master: keys::Master,
}

impl Person {
    pub fn new(name: &str) -> Person {
        let mut secret = [3u8; 32];
        secret[..name.len()].copy_from_slice(name.as_bytes());
        Person {
            name: name.to_string(),
            master: keys::Master::derive(&secret, &CHAIN, number(name), 0).unwrap(),
        }
    }

    /// The account's published first-contact key: 65 bytes.
    pub fn published(&self) -> Vec<u8> {
        self.master
            .first_contact()
            .unwrap()
            .public()
            .unwrap()
            .encode()
            .to_vec()
    }

    /// What a sender seals to for this account in the app: by anybody, from the published key.
    pub fn receiver_key(&self) -> [u8; 33] {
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
    pub fn own_key(&self, label: &str) -> [u8; 33] {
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

/// What the plugin reaches through its host.
#[derive(Default)]
pub struct World {
    pub people: BTreeMap<String, Person>,
    /// Accounts that exist and have published no key.
    pub keyless: BTreeSet<String>,
    /// Accounts whose key is not the one the device used before.
    pub changed: BTreeSet<String>,
    /// The chain's notices: (to, from).
    pub notices: BTreeSet<(String, String)>,
    /// Every account's app folder in Files: (account, path) -> bytes.
    pub files: BTreeMap<(String, String), Vec<u8>>,
    /// Each device's own table, by account.
    pub devices: BTreeMap<String, Store>,
    /// The device's clock when a module is started new (`call`): milliseconds since 1970. A module that
    /// goes on (`again`) reads the clock as the test last set it (`broker::set_now`).
    pub now_ms: u64,
    /// How often the plugin wrote to the device's table.
    pub table_writes: usize,
    /// What happened, in order: "tx <user>: <methods>", "write <user> <path>", "vault <user> <kind> <items>", "query <text>".
    pub log: Vec<String>,
    /// The next write to Files fails with these words.
    pub fail_write: Option<String>,
    /// The vault answers nothing: it is locked.
    pub vault_locked: bool,
    /// Every `badge_changed` the plugin raised to its views, in order: the value.
    pub raised: Vec<psibase_client_plugin::badge::Badge>,
    /// What the plugin asks is not answered until `release`: it is kept in `kept`.
    pub hold: bool,
    /// With `hold`: only an ask of this method is held back (none: every ask).
    pub hold_only: Option<&'static str>,
    pub kept: Vec<Envelope>,
    next: u64,
    /// The answers to the requests made of the plugin, until taken.
    replies: BTreeMap<u64, Result<Vec<u8>, String>>,
    /// The items of the live queries, until taken.
    items: BTreeMap<u64, Vec<Live>>,
}

/// The device's clock in a world as it is made: 1 January 2024, 00:00:00 UTC, in milliseconds. (Later than
/// every time the tests' letters say, but for those a test dates ahead on purpose.)
pub const NOW_MS: u64 = 1_704_067_200_000;

impl World {
    pub fn with(names: &[&str]) -> World {
        let mut world = World {
            now_ms: NOW_MS,
            ..World::default()
        };
        for name in names {
            world.people.insert(name.to_string(), Person::new(name));
        }
        world
    }

    pub fn count(&self, start: &str) -> usize {
        self.log
            .iter()
            .filter(|line| line.starts_with(start))
            .count()
    }

    /// THE ACCOUNT `text` SAYS, as this world keeps it (the name it was made with): the node and the host
    /// take an account by its name or by the text of its number, and both are the one account.
    pub fn who(&self, text: &str) -> String {
        let asked = AccountNumber::from_text(text).map(|account| account.value);
        self.people
            .keys()
            .chain(self.keyless.iter())
            .find(|name| asked.is_some() && Some(number(name)) == asked)
            .cloned()
            .unwrap_or_else(|| text.to_string())
    }

    fn key_of(&self, account: &str) -> KeyOf {
        let account = &self.who(account);
        let none = |state: u8| KeyOf {
            account: account.to_string(),
            app: APP.to_string(),
            state,
            ..KeyOf::default()
        };
        if self.changed.contains(account) {
            return none(key_state::CHANGED);
        }
        if self.keyless.contains(account) {
            return none(key_state::NO_KEYS);
        }
        match self.people.get(account) {
            Some(person) => KeyOf {
                key: person.receiver_key().to_vec(),
                kind: key_kind::FIRST_CONTACT,
                first_contact: person.published(),
                ..none(key_state::KEY)
            },
            None => none(key_state::NO_ACCOUNT),
        }
    }

    fn answer(&mut self, user: &str, query: &str) -> String {
        self.log.push(format!("query {query}"));
        let quoted = |after: &str| {
            let start = query.find(after).unwrap() + after.len();
            let end = query[start..].find('"').unwrap();
            query[start..start + end].to_string()
        };
        if query.contains("noticed(") {
            let to = self.who(&quoted("to: \""));
            let there = self.notices.contains(&(to, user.to_string()));
            return format!("{{\"data\":{{\"noticed\":{there}}}}}");
        }
        assert!(query.contains("notices("), "the plugin asked {query}");
        let from: Vec<String> = self
            .notices
            .iter()
            .filter(|(to, _)| to == user)
            // (As Mail's query service says a sender: the text of the account's NUMBER, which for a
            // hashed account is `#` and 13 characters, not the name.)
            .map(|(_, from)| format!("\"{}\"", AccountNumber::new(number(from)).text()))
            .collect();
        format!(
            "{{\"data\":{{\"notices\":{{\"from\":[{}],\"hasNextPage\":false,\"endCursor\":\"\"}}}}}}",
            from.join(",")
        )
    }

    /// A call of `method` by `from` (a view or a plugin) on a page of `origin`, as `user`: the plugin is new,
    /// signed in as `user`, and everything it asks is served from the world. The answer's bytes, or the error.
    pub fn call_from(
        &mut self,
        user: &str,
        from: &str,
        origin: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        broker::reset();
        broker::set_now(self.now_ms);
        mail_client_plugin::store::forget();
        broker::login(plugin, user, APP, CHAIN_HEX);
        self.serve(user, from, origin, method, body)
    }

    /// THE SAME MODULE GOES ON: a call of `method` to the plugin as it stands after the calls before
    /// (what it keeps in memory is there), `user` being the account signed in to it.
    pub fn again(&mut self, user: &str, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.serve(user, "mail/view", APP, method, body)
    }

    /// Another account signs in to the module as it stands (the broker's `login` again).
    pub fn sign_in(&mut self, user: &str) {
        broker::login(plugin, user, APP, CHAIN_HEX);
    }

    /// Delivers a request of `from` on a page of `origin` to the module as it stands. Its number.
    fn deliver(&mut self, from: &str, origin: &str, method: &str, body: Vec<u8>) -> u64 {
        self.next += 1;
        let request = self.next + 4;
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
        request
    }

    /// Everything the plugin says is taken and everything it asks is answered from the world, `user`
    /// being the account signed in, until it says nothing more.
    pub fn pump(&mut self, user: &str) {
        for _ in 0..10_000 {
            let out = broker::sent();
            if out.is_empty() {
                return;
            }
            for envelope in out {
                self.handle(user, envelope);
            }
        }
        panic!("the plugin never came to rest");
    }

    fn handle(&mut self, user: &str, envelope: Envelope) {
        // (The plugin is told the account as `user` writes it; the world serves the one account.)
        let user = &self.who(user);
        if let Some(request) = envelope.in_reply_to {
            if envelope.method == NEXT {
                self.items
                    .entry(request)
                    .or_default()
                    .push(psio::from_pssz(&envelope.body).unwrap());
            } else if envelope.method == OK {
                self.replies.insert(request, Ok(envelope.body));
            } else {
                self.replies.insert(
                    request,
                    Err(String::from_utf8_lossy(&envelope.body).to_string()),
                );
            }
            return;
        }
        if envelope.request == 0
            && envelope.to == psibase_client_plugin::envelope::VIEWS
            && envelope.method == "badge_changed"
        {
            let (value,): (psibase_client_plugin::badge::Badge,) =
                psio::from_pssz(&envelope.body).unwrap();
            self.raised.push(value);
        }
        if envelope.request == 0 {
            return;
        }
        // (Held back: the plugin waits for its answer until `release`.)
        if self.hold
            && self
                .hold_only
                .map_or(true, |method| envelope.method == method)
        {
            self.kept.push(envelope);
            return;
        }
        let id = envelope.request;
        let body = match (envelope.to.as_str(), envelope.method.as_str()) {
            ("key-roots", "key_of") => {
                let (account, app): (String, String) = psio::from_pssz(&envelope.body).unwrap();
                assert_eq!(app, APP, "a key in another app was asked for");
                psio::to_pssz(&self.key_of(&account))
            }
            ("ipfs", "app_read") => {
                let (path,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                psio::to_pssz(&self.files.get(&(user.to_string(), path)).cloned())
            }
            ("ipfs", "app_read_of") => {
                let (account, path): (String, String) = psio::from_pssz(&envelope.body).unwrap();
                // (Files takes an account as its name or as the text of its number.)
                let asked = AccountNumber::from_text(&account).map(|account| account.value);
                let found = self
                    .files
                    .iter()
                    .find(|((owner, at), _)| Some(number(owner)) == asked && *at == path)
                    .map(|(_, bytes)| bytes.clone());
                psio::to_pssz(&found)
            }
            ("ipfs", "app_list") => {
                let (path,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                let inside = format!("{path}/");
                let entries: Vec<ipfs_client_api::apps::AppEntry> = self
                    .files
                    .iter()
                    .filter(|((account, at), _)| account == user && at.starts_with(&inside))
                    .map(|((_, at), bytes)| ipfs_client_api::apps::AppEntry {
                        name: at[inside.len()..].to_string(),
                        kind: "file".into(),
                        size: bytes.len() as u64,
                    })
                    .collect();
                psio::to_pssz(&(!entries.is_empty()).then_some(entries))
            }
            ("ipfs", "app_write") => {
                let (path, bytes): (String, Vec<u8>) = psio::from_pssz(&envelope.body).unwrap();
                if let Some(why) = self.fail_write.take() {
                    broker::reply(
                        plugin,
                        id,
                        psibase_client_plugin::envelope::ERROR,
                        psio::to_pssz(&why),
                    );
                    return;
                }
                self.log.push(format!("write {user} {path}"));
                self.files.insert((user.to_string(), path), bytes);
                Vec::new()
            }
            (HOST, "query") => {
                let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                let query = String::from_utf8(a.request.body).unwrap();
                psio::to_pssz(&self.answer(user, &query).into_bytes())
            }
            (HOST, "submit") => {
                let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                let mut methods = Vec::new();
                for action in &a.actions {
                    assert_eq!(action.method, "notify", "an action the service has not");
                    let (to,): (u64,) = psio::from_pssz(&action.data).unwrap();
                    let to = self
                        .people
                        .keys()
                        .chain(self.keyless.iter())
                        .find(|name| number(name) == to)
                        .expect("a notice at an account that is not one")
                        .clone();
                    self.notices.insert((to, user.to_string()));
                    methods.push(action.method.clone());
                }
                self.log.push(format!("tx {user}: {}", methods.join(" ")));
                psio::to_pssz(&Applied {
                    id: "tx1".into(),
                    ..Default::default()
                })
            }
            (HOST, "app_pub") => {
                let a: args::app_pub = psio::from_pssz(&envelope.body).unwrap();
                psio::to_pssz(&self.people[user].own_key(&a.label).to_vec())
            }
            (HOST, "app_decap") => {
                let a: args::app_decap = psio::from_pssz(&envelope.body).unwrap();
                assert!(
                    !a.items.is_empty(),
                    "the vault refuses an ask with no items"
                );
                if self.vault_locked {
                    broker::reply(
                        plugin,
                        id,
                        psibase_client_plugin::envelope::ERROR,
                        // (As the host says it: the failure's kind, then its words.)
                        psio::to_pssz(&psibase_client_plugin::failure(
                            psibase_client_plugin::kind::VAULT_LOCKED,
                            "the vault is locked",
                        )),
                    );
                    return;
                }
                self.log
                    .push(format!("vault {user} {} {}", a.key.kind, a.items.len()));
                psio::to_pssz(&self.people[user].decap(&a.key, &a.items))
            }
            (HOST, "table_get") => {
                let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                let store = self.devices.entry(user.to_string()).or_default();
                psio::to_pssz(&store.get(&a.table, &a.key))
            }
            (HOST, "table_apply") => {
                let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                self.table_writes += 1;
                let store = self.devices.entry(user.to_string()).or_default();
                psio::to_pssz(&store.apply(&a.writes))
            }
            (HOST, "subscribe") => return,
            (to, method) => panic!("the plugin asked {to} for {method}"),
        };
        broker::reply(plugin, id, OK, body);
    }

    fn serve(
        &mut self,
        user: &str,
        from: &str,
        origin: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        let request = self.deliver(from, origin, method, body);
        self.pump(user);
        self.replies
            .remove(&request)
            .unwrap_or_else(|| panic!("no answer to {method}"))
    }

    // ---- what the live tests need: a request that is not answered at once ----

    /// Mail's own view asks `method` of the module as it stands and does not wait for the answer. Its number.
    pub fn start(&mut self, user: &str, method: &str, body: Vec<u8>) -> u64 {
        let request = self.deliver("mail/view", APP, method, body);
        self.pump(user);
        request
    }

    /// The answer `request` got, if it got one: its bytes, or the failure's text.
    pub fn answered(&mut self, user: &str, request: u64) -> Option<Result<Vec<u8>, String>> {
        self.pump(user);
        self.replies.remove(&request)
    }

    /// Mail's own view opens a live query on the module as it stands. Its number.
    pub fn open(&mut self, user: &str, query: Vec<u8>) -> u64 {
        self.start(user, "live", psio::to_pssz(&(query,)))
    }

    /// The items the live query `request` was answered with since last asked.
    pub fn items(&mut self, user: &str, request: u64) -> Vec<Live> {
        self.pump(user);
        self.items.remove(&request).unwrap_or_default()
    }

    /// The one item that came since last asked.
    pub fn item(&mut self, user: &str, request: u64) -> Live {
        let mut items = self.items(user, request);
        assert_eq!(items.len(), 1, "one answer: {items:?}");
        items.remove(0)
    }

    /// The view lets go of the live query `request`: the client says so to the module.
    pub fn withdraw(&mut self, user: &str, request: u64) {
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
        self.pump(user);
    }

    /// What the plugin asked while `hold` was set is answered now, and what follows of it.
    pub fn release(&mut self, user: &str) {
        self.hold = false;
        for envelope in std::mem::take(&mut self.kept) {
            self.handle(user, envelope);
        }
        self.pump(user);
    }

    /// A module as new, signed in as `user`: nothing is held, nothing is open.
    pub fn fresh(&mut self, user: &str) {
        broker::reset();
        broker::set_now(self.now_ms);
        mail_client_plugin::store::forget();
        broker::login(plugin, user, APP, CHAIN_HEX);
        self.pump(user);
    }

    /// The same from Mail's own page.
    pub fn call(&mut self, user: &str, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_from(user, "mail/view", APP, method, body)
    }

    pub fn send(
        &mut self,
        user: &str,
        to: &str,
        subject: &str,
        body: &str,
        in_reply_to: &str,
    ) -> Result<mail_client_plugin::api::Sent, String> {
        self.call(
            user,
            "send",
            psio::to_pssz(&(
                to.to_string(),
                subject.to_string(),
                body.to_string(),
                in_reply_to.to_string(),
            )),
        )
        .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    pub fn inbox(&mut self, user: &str) -> mail_client_plugin::api::Inbox {
        psio::from_pssz(&self.call(user, "inbox", psio::to_pssz(&())).unwrap()).unwrap()
    }

    pub fn sent(&mut self, user: &str) -> Vec<mail_client_plugin::api::Message> {
        psio::from_pssz(&self.call(user, "sent", psio::to_pssz(&())).unwrap()).unwrap()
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
        let schema = psio::graphql::GqlSchema::from_bytes(mail_client_plugin::api::live::SCHEMA)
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

    /// The request's bytes, with `variables` (JSON).
    pub fn request(&self, variables: &str) -> Vec<u8> {
        let values = psio::graphql::variables_from_json(variables).unwrap();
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
