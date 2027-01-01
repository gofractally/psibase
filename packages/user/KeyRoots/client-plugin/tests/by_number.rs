//! AN ACCOUNT IS ITS NUMBER, whichever of its texts an app's plugin hands
//! over: a hashed account's name, or the text of its number (`#` and 13
//! characters). What the device remembers of an account is kept by the
//! number, so it is one row under either text and a key that changed is
//! said CHANGED under either; and the directory's service and the host's
//! vault calls are asked by the account's registered NAME, which is the one
//! text they take.
//!
//! The host played here is one device signed in as `alice`. Its node
//! answers by the rules of the directory's query service as they are
//! written there (`query-service/src/lib.rs`, `checked_name`, `keysOf`,
//! `rootsOf`): a `#` text of a hashed account is refused, a hashed name
//! that is not the registered spelling is refused, and a name nobody has is
//! `no-account`. Its `account_names` answers as `host::account_names` says
//! a host does: the registered spelling, else the text of the number, and
//! a refusal of more numbers at once than one call names (the library's
//! `MAX_ACCOUNT_NAMES`). It keeps the name of every
//! table the plugin names to it, the name it was handed in each of the
//! vault's calls, and how many numbers each `account_names` asked about.

use key_roots_client_api::{
    account_text, changed, fingerprint, first_contact_key, key_kind, key_state, state, AskMade,
    Changed, ChangedKeys, ChangedSeen, Entry, KeyOf, Remembered, MAX_REMEMBERED_BY_APP, NO_APP,
    SERVICE,
};
use key_roots_client_plugin::__dispatcher as plugin;
use psibase::AccountNumber;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{MadeAsk, OpenedAnswer};
use psibase_client_plugin::names::MAX_ACCOUNT_NAMES;
use psibase_client_plugin::page::MAX_PAGE;
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::{Store, Write};
use psibase_client_plugin::table::{Row, Table};
use std::collections::{BTreeMap, BTreeSet};

const APP: &str = "notes";
const PANEL: &str = "key-roots/view";

/// A hashed account: its registered name, and the text of its number.
const NAME: &str = "tkbznonku";
const NUMBER: &str = "#lahl5g6q6hxia";
/// Another hashed account.
const OTHER: &str = "a-very-long-account-name";

fn number(name: &str) -> u64 {
    AccountNumber::from_exact(name).unwrap().value
}

#[test]
fn the_accounts_of_these_tests_are_what_they_are_said_to_be() {
    let account = AccountNumber::from_exact(NAME).unwrap();
    assert!(account.is_hashed());
    assert_eq!(account.to_string(), NUMBER);
    assert_eq!(AccountNumber::from_exact(NUMBER).unwrap(), account);
    let other = AccountNumber::from_exact(OTHER).unwrap();
    assert!(other.is_hashed());
    assert_ne!(other, account);
    assert!(!AccountNumber::from_exact("bob").unwrap().is_hashed());
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}
/// A published first-contact key of the vectors.
fn published(case: usize) -> Vec<u8> {
    let path = format!(
        "{}/../../../../rust/psibase_app_keys/vectors/app-keys.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let file: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    unhex(file["cases"][case]["first_contact"].as_str().unwrap())
}
fn plain(first: &[u8], name: &str) -> Vec<u8> {
    first_contact_key(first, name).unwrap().to_vec()
}

/// What the played host answers `account_names` with for a hashed number.
enum Names {
    /// As a host does: the registered spelling, else the text of the number.
    Registry,
    /// This spelling, whatever the number.
    Says(&'static str),
    /// The host has no such call.
    NoCall,
    /// As a host does, but A LIST OF THIS MANY NAMES whatever was asked: the first name that many times.
    Count(usize),
}

/// The words of the refusal of a list of names that is not one name for each number asked.
const ANOTHER_LENGTH: &str = "the host answered another number of account names than were asked";

/// The words `key_reply` refuses a caller in that does not hand over for its own app.
const NOT_ITS_OWN: &str =
    "an app hands over what came in its own messages: the app is the one whose plugin calls";

struct Host {
    store: Store,
    /// Whether somebody is signed in. With nobody, this host refuses to say what an account is called, in words
    /// of its own (a host reads a name as the signed-in account).
    signed_in: bool,
    /// THE REGISTRY: a hashed account's number, and the spelling it is registered under.
    registry: BTreeMap<u64, String>,
    /// THE DIRECTORY: an account's number, and its published key.
    chain: BTreeMap<u64, Vec<u8>>,
    /// What it holds as an account's plain row in an app (the two numbers); none: the app has no row of the account.
    rows: BTreeMap<(u64, u64), Vec<u8>>,
    names: Names,
    /// Every query the plugin had the host make of its service, in order.
    queries: Vec<String>,
    /// How often `account_names` was asked.
    named: usize,
    /// How many numbers each `account_names` asked about, in order. (More at once than `MAX_ACCOUNT_NAMES` this
    /// host refuses, as a host does.)
    names_asked: Vec<usize>,
    /// EVERY TABLE THE PLUGIN NAMED TO THE HOST, in a read of a row, a walk or a write.
    tables: BTreeSet<String>,
    /// The questions the plugin had the person asked (their titles), and the choice the person makes.
    asked: Vec<String>,
    says: u32,
    /// The vault's calls, each with THE NAME IT WAS HANDED for the account.
    asks: Vec<(String, String)>,
    answered: Vec<(String, String, Vec<u8>)>,
    opened: Vec<(String, String, Vec<u8>, Vec<u8>)>,
    opens_as: Option<(u8, Vec<u8>)>,
    next: u64,
}

impl Host {
    fn start() -> Host {
        Host::start_as("alice")
    }

    fn start_as(user: &str) -> Host {
        broker::reset();
        broker::login(plugin, user, "key-roots", "c0ffee");
        let mut host = Host {
            store: Store::default(),
            signed_in: !user.is_empty(),
            registry: BTreeMap::new(),
            chain: BTreeMap::new(),
            rows: BTreeMap::new(),
            names: Names::Registry,
            queries: Vec::new(),
            named: 0,
            names_asked: Vec::new(),
            tables: BTreeSet::new(),
            asked: Vec::new(),
            says: 0,
            asks: Vec::new(),
            answered: Vec::new(),
            opened: Vec::new(),
            opens_as: None,
            next: 100,
        };
        host.serve(None);
        host
    }

    /// An account is registered under `name` and publishes `first`.
    fn account(&mut self, name: &str, first: &[u8]) {
        let account = AccountNumber::from_exact(name).unwrap();
        if account.is_hashed() {
            self.registry.insert(account.value, name.to_string());
        }
        self.chain.insert(account.value, first.to_vec());
    }

    /// THE SERVICE'S CHECK OF A NAME (`checked_name`): its number, or the refusal's words.
    fn checked(&self, name: &str) -> Result<AccountNumber, &'static str> {
        let id = AccountNumber::from_exact(name).map_err(|_| "invalid account name")?;
        if id.is_hashed() {
            if name.starts_with('#') {
                return Err("expected a full account name");
            }
            if let Some(spelling) = self.registry.get(&id.value) {
                if spelling != name {
                    return Err("account name does not match the registry");
                }
            }
        }
        Ok(id)
    }

    /// Whether there is such an account: a hashed one is registered, and every readable one is taken to be.
    fn exists(&self, id: AccountNumber) -> bool {
        !id.is_hashed() || self.registry.contains_key(&id.value)
    }

    /// The directory's answer to a query of the plugin's.
    fn query(&mut self, text: &str) -> String {
        self.queries.push(text.to_string());
        let quoted: Vec<&str> = text.split('"').collect();
        let refused =
            |words: &str| format!(r#"{{"data":null,"errors":[{{"message":"{words}"}}]}}"#);
        if text.starts_with("query { rootsOf(accounts: [\"") {
            // (Every account of the one query, in order; nobody has roots. One that is refused refuses the query.)
            let mut entries = Vec::new();
            for account in quoted.iter().skip(1).step_by(2) {
                match self.checked(account) {
                    Err(words) => return refused(words),
                    Ok(id) => entries.push(format!(
                        r#"{{"account":"{account}","state":"{}","roots":null}}"#,
                        if self.exists(id) {
                            "no-roots"
                        } else {
                            "no-account"
                        }
                    )),
                }
            }
            return format!(r#"{{"data":{{"rootsOf":[{}]}}}}"#, entries.join(","));
        }
        assert!(
            text.starts_with("query { keysOf(accounts: [\"") && quoted.len() == 5,
            "the plugin asked its service: {text}"
        );
        let (account, app) = (quoted[1], quoted[3]);
        // (The app is named by its name, as the account is: the service checks it the same way, and first.)
        let app = match self.checked(app) {
            Ok(app) => app,
            Err(words) => return refused(words),
        };
        let id = match self.checked(account) {
            Ok(id) => id,
            Err(words) => return refused(words),
        };
        let row = self.rows.get(&(id.value, app.value));
        let (state, kind, key, first) = match (self.chain.get(&id.value), row) {
            (Some(first), Some(row)) => ("key", 1, hex(row), hex(first)),
            (Some(first), None) => ("first-contact", 0, String::new(), hex(first)),
            (None, _) if self.exists(id) => ("no-keys", 0, String::new(), String::new()),
            (None, _) => ("no-account", 0, String::new(), String::new()),
        };
        format!(
            r#"{{"data":{{"keysOf":[{{"account":"{account}","state":"{state}","kind":{kind},"key":"{key}","firstContact":"{first}"}}]}}}}"#
        )
    }

    /// The published key the host's vault calls read for the account an app's plugin names by `text`.
    fn first_contact(&self, text: &str) -> Option<Vec<u8>> {
        self.chain
            .get(&AccountNumber::from_exact(text).ok()?.value)
            .cloned()
    }

    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..100_000 {
            let out = broker::sent();
            if out.is_empty() {
                return reply;
            }
            for envelope in out {
                if request.is_some() && envelope.in_reply_to == request {
                    reply = Some(envelope);
                    continue;
                }
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                assert_eq!(
                    envelope.to, HOST,
                    "the plugin sent a request to {}",
                    envelope.to
                );
                let id = envelope.request;
                let refuse = |words: &str| {
                    broker::reply(plugin, id, ERROR, psio::to_pssz(&words.to_string()))
                };
                let body = match envelope.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        self.tables.insert(a.table.clone());
                        psio::to_pssz(&self.store.get(&a.table, &a.key).unwrap())
                    }
                    "table_scan" => {
                        let a: args::table_scan = psio::from_pssz(&envelope.body).unwrap();
                        self.tables.insert(a.table.clone());
                        psio::to_pssz(&self.store.scan(&a.table, &a.page).unwrap())
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        self.tables
                            .extend(a.writes.iter().map(|write| write.table.clone()));
                        psio::to_pssz(&self.store.apply(&a.writes).unwrap())
                    }
                    "ask" => {
                        let a: args::ask = psio::from_pssz(&envelope.body).unwrap();
                        self.asked.push(a.question.title);
                        psio::to_pssz(&self.says)
                    }
                    method @ ("read" | "query") => {
                        let text = if method == "read" {
                            let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                            String::from_utf8(a.request.body).unwrap()
                        } else {
                            let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                            String::from_utf8(a.request.body).unwrap()
                        };
                        let body = self.query(&text);
                        if method == "query" {
                            psio::to_pssz(&body.into_bytes())
                        } else {
                            psio::to_pssz(&Stamped {
                                body: body.into_bytes(),
                                block: Some(Stamp {
                                    number: 7,
                                    id: String::new(),
                                }),
                            })
                        }
                    }
                    "account_names" => {
                        let a: args::account_names = psio::from_pssz(&envelope.body).unwrap();
                        self.named += 1;
                        self.names_asked.push(a.numbers.len());
                        if !self.signed_in {
                            refuse("host: account_names: no account to read as");
                            continue;
                        }
                        if a.numbers.len() > MAX_ACCOUNT_NAMES {
                            refuse(&format!(
                                "host: at most {MAX_ACCOUNT_NAMES} accounts are named at once"
                            ));
                            continue;
                        }
                        if let Names::NoCall = self.names {
                            refuse("no such method: account_names");
                            continue;
                        }
                        let mut names: Vec<String> = a
                            .numbers
                            .iter()
                            .map(|value| {
                                let account = AccountNumber::new(*value);
                                match (&self.names, account.is_hashed()) {
                                    (_, false) => account.to_string(),
                                    (Names::Says(spelling), true) => spelling.to_string(),
                                    (_, true) => self
                                        .registry
                                        .get(value)
                                        .cloned()
                                        .unwrap_or_else(|| account.to_string()),
                                }
                            })
                            .collect();
                        if let Names::Count(count) = self.names {
                            names = vec![names.first().cloned().unwrap_or_default(); count];
                        }
                        psio::to_pssz(&names)
                    }
                    "key_ask" => {
                        let a: args::key_ask = psio::from_pssz(&envelope.body).unwrap();
                        self.asks.push((a.to.clone(), a.app.clone()));
                        let Some(first_contact) = self.first_contact(&a.to) else {
                            refuse("host: key_ask: no published key");
                            continue;
                        };
                        let mut ask = vec![self.asks.len() as u8; 16];
                        ask.extend_from_slice(&plain(&first_contact, "eph"));
                        psio::to_pssz(&MadeAsk { ask, first_contact })
                    }
                    "key_answer" => {
                        let a: args::key_answer = psio::from_pssz(&envelope.body).unwrap();
                        self.answered.push((a.from, a.app, a.ask));
                        psio::to_pssz(&vec![5u8; 66])
                    }
                    "key_answer_open" => {
                        let a: args::key_answer_open = psio::from_pssz(&envelope.body).unwrap();
                        let first_contact = self.first_contact(&a.from).unwrap_or_default();
                        self.opened.push((a.from, a.app, a.ask, a.answer));
                        psio::to_pssz(&match &self.opens_as {
                            Some((kind, key)) => OpenedAnswer {
                                opened: true,
                                kind: *kind,
                                key: key.clone(),
                                first_contact,
                            },
                            None => OpenedAnswer::default(),
                        })
                    }
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, id, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    fn call<A, R>(&mut self, from: &str, method: &str, arguments: A) -> Result<R, String>
    where
        A: psio::pssz::PsszPack<psio::Pssz>,
        R: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>,
    {
        self.next += 1;
        broker::request(plugin, from, self.next, method, psio::to_pssz(&arguments));
        let reply = self.serve(Some(self.next)).expect("an answer");
        if reply.method == OK {
            Ok(psio::from_pssz::<R>(&reply.body).unwrap_or_else(|e| panic!("{method}: {e}")))
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    fn key_of(&mut self, account: &str) -> Result<KeyOf, String> {
        self.call(APP, "key_of", (account.to_string(), APP.to_string()))
    }
    /// The app's plugin has the person asked about `account`'s changed key in the app.
    fn review_key(&mut self, account: &str) -> Result<bool, String> {
        self.call(APP, "review_key", (account.to_string(), APP.to_string()))
    }
    /// The person's press in the panel on a listed key.
    fn press(&mut self, method: &str, account: &str, app: &str, now: &str) -> Result<bool, String> {
        self.call(
            PANEL,
            method,
            (account.to_string(), app.to_string(), now.to_string()),
        )
    }
    /// The account's plain row in the app of these tests is `key` from now on.
    fn row(&mut self, account: &str, key: &[u8]) {
        self.rows
            .insert((number(account), number(APP)), key.to_vec());
    }
    /// The app's plugin hands over an answer that came beside a message from `account`.
    fn came(&mut self, account: &str, answer: &[u8]) {
        let said: Result<Option<Vec<u8>>, String> = self.call(
            APP,
            "key_reply",
            (
                account.to_string(),
                APP.to_string(),
                None::<Vec<u8>>,
                Some(answer.to_vec()),
            ),
        );
        assert_eq!(said, Ok(None));
    }
    fn changed_keys(&mut self) -> ChangedKeys {
        self.call(PANEL, "changed_keys", ()).unwrap()
    }
    /// The accounts the service was asked about, in order.
    fn asked_about(&self) -> Vec<&str> {
        self.queries
            .iter()
            .map(|query| query.split('"').nth(1).unwrap())
            .collect()
    }
}

/// An answer that names `ask`: its 16 bytes, then a box of a plain key's size filled with `fill`.
fn answer_to(ask: &[u8], fill: u8) -> Vec<u8> {
    let mut answer = ask[..16].to_vec();
    answer.extend_from_slice(&[fill; 50]);
    answer
}

/// Each text of the account first, the other second.
const BOTH_WAYS: [(&str, &str); 2] = [(NAME, NUMBER), (NUMBER, NAME)];

#[test]
fn a_key_remembered_under_one_text_is_said_changed_under_the_other() {
    let (first, second) = (published(0), published(1));
    for (one, other) in BOTH_WAYS {
        let mut host = Host::start();
        host.account(NAME, &first);
        // FIRST CONTACT under one text: the key, and it is remembered.
        let said = host.key_of(one).unwrap();
        assert_eq!(
            (said.state, &said.key[..]),
            (key_state::KEY, &plain(&first, APP)[..]),
            "{one}"
        );
        assert_eq!(host.store.len("AccountKeyByNumber"), 1, "{one}");
        // The same key under the other text is the same key, and nothing more is remembered.
        let again = host.key_of(other).unwrap();
        assert_eq!(
            (again.state, &again.key[..]),
            (key_state::KEY, &plain(&first, APP)[..]),
            "{other}"
        );
        assert_eq!(host.store.len("AccountKeyByNumber"), 1, "{other}");
        // THE KEY CHANGES. Under the OTHER text it is not a first contact: CHANGED, and no key. (What it was is not
        // an app's plugin's to be told: the panel's list below says it.)
        host.account(NAME, &second);
        let said = host.key_of(other).unwrap();
        assert_eq!(
            (said.state, said.changed, said.key.len()),
            (key_state::CHANGED, changed::ACCOUNT, 0),
            "remembered as {one}, asked as {other}"
        );
        // (THE NOTE OF IT WAS WRITTEN, and its table named to the host for that: so far the table has been written
        // and nothing else, neither read nor walked.)
        assert!(host.tables.contains(ChangedSeen::NAME), "{one}");
        // And under the text it was remembered by.
        let said = host.key_of(one).unwrap();
        assert_eq!(
            (said.state, said.changed, said.key.len()),
            (key_state::CHANGED, changed::ACCOUNT, 0),
            "{one}"
        );
        // ONE key that changed, listed once, by the account's NAME.
        let listed = host.changed_keys();
        assert_eq!(listed.keys.len(), 1, "{one}");
        assert_eq!(
            (
                &listed.keys[0].account[..],
                &listed.keys[0].app[..],
                &listed.keys[0].was,
                &listed.keys[0].now
            ),
            (NAME, "", &fingerprint(&first), &fingerprint(&second)),
            "{one}"
        );
        assert_eq!(host.store.len("ChangedKeyByNumber"), 1, "{one}");
        // THE PERSON ADOPTS IT under one text: it is the key under the other.
        assert_eq!(
            host.call::<_, bool>(
                PANEL,
                "adopt_key",
                (one.to_string(), String::new(), fingerprint(&second))
            ),
            Ok(true),
            "{one}"
        );
        let said = host.key_of(other).unwrap();
        assert_eq!(
            (said.state, &said.key[..]),
            (key_state::KEY, &plain(&second, APP)[..]),
            "{other}"
        );
        assert!(host.changed_keys().keys.is_empty(), "{one}");
        assert_eq!(host.store.len("AccountKeyByNumber"), 1, "{one}");
    }
}

#[test]
fn the_service_is_asked_by_the_registered_name_whichever_text_was_handed_over() {
    let first = published(0);
    let mut host = Host::start();
    host.account(NAME, &first);
    host.key_of(NUMBER).unwrap();
    host.key_of(NAME).unwrap();
    assert_eq!(host.asked_about(), [NAME, NAME]);
    // (A name is not asked of the host: only a number's text is.)
    assert_eq!(host.named, 1);
    // A readable account is its own text: nothing is asked of the host for it.
    host.account("bob", &first);
    host.key_of("bob").unwrap();
    assert_eq!(host.asked_about(), [NAME, NAME, "bob"]);
    assert_eq!(host.named, 1);
}

#[test]
fn the_answer_says_the_text_it_was_asked_under_and_seals_the_same_under_either() {
    let first = published(0);
    let mut host = Host::start();
    host.account(NAME, &first);
    let (by_name, by_number) = (host.key_of(NAME).unwrap(), host.key_of(NUMBER).unwrap());
    assert_eq!(
        (&by_name.account[..], &by_number.account[..]),
        (NAME, NUMBER)
    );
    let seal = |key: &KeyOf| key.seal(&[8; 32], b"note/1", b"hello", &[9; 32]);
    let sealed = seal(&by_name).expect("a box");
    assert_eq!(seal(&by_number).as_ref(), Ok(&sealed));
    // (To the account, and to nobody else: another account's box of the same is A BOX, and another one.)
    host.account(OTHER, &first);
    let to_other = seal(&host.key_of(OTHER).unwrap()).expect("a box for the other account");
    assert_ne!(to_other, sealed);
}

#[test]
fn a_name_nobody_has_is_no_account_by_the_directorys_word() {
    let mut host = Host::start();
    // What the service says of a NAME nobody has: asked, and answered.
    let by_name = host.key_of(NAME).unwrap();
    assert_eq!(
        (by_name.state, by_name.key.len()),
        (key_state::NO_ACCOUNT, 0)
    );
    assert_eq!(host.asked_about(), [NAME]);
}

/// The words a call fails with where the host has no name for the account it was asked about under `text`.
fn no_name_for(text: &str) -> String {
    format!("the host could not say what the account {text} is called")
}

#[test]
fn a_call_about_an_account_the_host_cannot_name_fails_in_words_and_the_directory_is_not_asked() {
    let first = published(0);
    // (The host has no such call; or it has no name for the number, and answers the text of it.)
    for unnamed in [Names::NoCall, Names::Says(NUMBER)] {
        let mut host = Host::start();
        // The account is there, and this device has used its key (asked about by its name).
        host.account(NAME, &first);
        host.key_of(NAME).unwrap();
        let (asked, before) = (host.queries.len(), host.store.clone());
        // THE HOST CANNOT SAY WHAT THE NUMBER IS CALLED, and each call about the account is made under the text of
        // the number: the app's two, and the panel's press for the account's own key and for its key in the app.
        host.names = unnamed;
        let said = [
            host.key_of(NUMBER).map(|_| ()),
            host.review_key(NUMBER).map(|_| ()),
            host.press("adopt_key", NUMBER, "", &fingerprint(&first))
                .map(|_| ()),
            host.press("adopt_key", NUMBER, APP, &fingerprint(&first))
                .map(|_| ()),
        ];
        // EACH FAILS, saying that, with the text it was asked under. None answers "no account": that is the
        // directory's word, and THE DIRECTORY WAS NOT ASKED: it takes a name, and no other text is tried on it.
        // AND THE DEVICE HOLDS WHAT IT HELD: no table was written by any of the four.
        assert_eq!(
            (said, host.queries.len(), &host.store),
            ([(); 4].map(|_| Err(no_name_for(NUMBER))), asked, &before)
        );
    }
}

#[test]
fn the_press_for_the_own_key_of_an_account_this_device_never_used_answers_false_and_asks_nobody() {
    let first = published(0);
    let mut host = Host::start();
    // A hashed account that is there, WHOSE KEY THIS DEVICE NEVER USED; and a host that cannot say what a number
    // is called (it has no such call).
    host.account(NAME, &first);
    host.names = Names::NoCall;
    let before = host.store.clone();
    // THE PANEL'S PRESS for the account's own key, under the text of its number.
    let said = host.press("adopt_key", NUMBER, "", &fingerprint(&first));
    // FALSE, and not a failure for want of a name: there is nothing to adopt, which is found by the number before
    // a name is needed. NOBODY WAS ASKED (not the host for a name, not the directory, not the person), AND THE
    // DEVICE HOLDS WHAT IT HELD: no table was written. (The table of what is remembered of an account WAS named
    // to the host, for the read that found nothing: the last member.)
    assert_eq!(
        (
            said,
            host.named,
            host.queries.len(),
            host.asked.len(),
            host.store,
            host.tables.contains(Remembered::NAME)
        ),
        (Ok(false), 0, 0, 0, before, true)
    );
}

#[test]
fn the_vault_is_handed_no_text_of_a_number_where_the_host_has_no_name_for_the_account() {
    // (The host has no such call; or nobody registered the number, and the host answers the text of it.)
    for unnamed in [Names::NoCall, Names::Registry] {
        let mut host = Host::start();
        host.names = unnamed;
        // AN ASK THAT CAME in a message from the account, handed over under the text of its number, for the
        // vault's answer to ride the next message.
        let reply: Result<Option<Vec<u8>>, String> = host.call(
            APP,
            "key_reply",
            (
                NUMBER.to_string(),
                APP.to_string(),
                Some(vec![7u8; 49]),
                None::<Vec<u8>>,
            ),
        );
        // THE VAULT WAS NOT ASKED: it reads an account's published key by the account's NAME, and there is none
        // to hand it. Nothing to put, as where the vault refuses.
        assert_eq!((reply, host.answered.clone()), (Ok(None), Vec::new()));
    }
}

#[test]
fn a_host_that_names_another_account_is_not_believed() {
    let (first, second) = (published(0), published(1));
    let mut host = Host::start();
    host.account(NAME, &first);
    host.account(OTHER, &second);
    // THE HOST SAYS THE NUMBER IS CALLED WHAT ANOTHER ACCOUNT IS CALLED. The service would answer that other
    // account's key for the name, and rightly: so it is never asked.
    host.names = Names::Says(OTHER);
    let said = host.key_of(NUMBER);
    assert!(
        said.as_ref()
            .is_err_and(|words| words.contains("is not what the account is called")),
        "{said:?}"
    );
    assert!(host.asked_about().is_empty());
    assert_eq!(host.store.len("AccountKeyByNumber"), 0);
    // (No text of the number is in what is said.)
    assert!(!said.unwrap_err().contains(NUMBER));
}

#[test]
fn a_name_the_registry_spells_otherwise_is_said_as_the_service_says_it_and_not_asked_again() {
    let mut host = Host::start();
    host.account(NAME, &published(0));
    // The registry holds ANOTHER spelling for the number than the one asked by.
    host.registry
        .insert(number(NAME), "another-spelling-of-it".into());
    let typed = host.key_of(NAME).unwrap_err();
    assert!(
        typed.contains("account name does not match the registry"),
        "{typed}"
    );
    assert_eq!(host.asked_about(), [NAME]);
    // THE SAME where the name came from the host, for the number's text: said the same, and asked ONCE.
    host.names = Names::Says(NAME);
    let looked_up = host.key_of(NUMBER).unwrap_err();
    assert_eq!(looked_up, typed);
    assert_eq!(host.asked_about(), [NAME, NAME]);
    assert_eq!(host.store.len("AccountKeyByNumber"), 0);
}

/// TEXTS THAT ARE NO ACCOUNT'S: a numbered account, what is no name, the empty text, texts of a number that are not
/// one, and last THE ONE TEXT THAT READS TO THE NUMBER 0, which no account has.
const NO_ACCOUNTS: [&str; 8] = [
    "bob+1",
    "Bob",
    "",
    "#",
    "#lahl5g6q6hxia+1",
    "b ob",
    "#LAHL5G6Q6HXIA",
    "#aaaaaaaaaaaaa",
];

#[test]
fn a_text_that_is_no_accounts_or_no_apps_is_refused_at_the_edge_of_every_call_and_nobody_is_asked()
{
    // (WHY THE LAST OF THE EIGHT IS AMONG THEM. `#aaaaaaaaaaaaa` is not a text that is merely wrong, as `#` is: it
    // is how the number 0 is written wherever a text of it is written at all. The number 1, the first numbered
    // account of 0, is that text with `+1`. So it reads to 0, the number no account has.)
    assert_eq!(account_text(1), "#aaaaaaaaaaaaa+1");
    let mut host = Host::start();
    host.account("bob", &published(0));
    host.account(NAME, &published(0));
    let now = "0000 0000 0000 0000";
    // IN THE ACCOUNT'S PLACE, in every call that takes an account's text: the app's three, the panel's two
    // presses (the first for the account's own key and for its key in an app), and `roots_of` beside a text that
    // IS an account's (the text of a number, which the host would be asked about).
    let mut said = Vec::new();
    for text in NO_ACCOUNTS {
        let handed = (
            text.to_string(),
            APP.to_string(),
            Some(vec![7u8; 49]),
            Some(vec![7u8; 66]),
        );
        let listed = (vec![NUMBER.to_string(), text.to_string()],);
        said.extend([
            ("key_of", text, host.key_of(text).map(|_| ())),
            ("review_key", text, host.review_key(text).map(|_| ())),
            (
                "key_reply",
                text,
                host.call::<_, Option<Vec<u8>>>(APP, "key_reply", handed)
                    .map(|_| ()),
            ),
            (
                "adopt_key",
                text,
                host.press("adopt_key", text, "", now).map(|_| ()),
            ),
            (
                "adopt_key in an app",
                text,
                host.press("adopt_key", text, APP, now).map(|_| ()),
            ),
            (
                "dismiss_key",
                text,
                host.press("dismiss_key", text, APP, now).map(|_| ()),
            ),
            (
                "roots_of",
                text,
                host.call::<_, Vec<Entry>>(APP, "roots_of", listed)
                    .map(|_| ()),
            ),
        ]);
    }
    // EACH IS REFUSED IN THE EDGE'S WORDS, whichever call it was handed to.
    let refused: Vec<_> = said
        .iter()
        .map(|(call, text, _)| {
            (
                *call,
                *text,
                Err::<(), _>(format!("{text:?} is not an account name")),
            )
        })
        .collect();
    assert_eq!(said, refused);

    // IN THE APP'S PLACE, in every call where the panel may name any app: the text that reads to 0, and a text
    // that is no name. (The account is one the host is not asked about.)
    let mut said = Vec::new();
    for text in ["#aaaaaaaaaaaaa", "Not A Name"] {
        let named = ("bob".to_string(), text.to_string());
        said.extend([
            (
                "key_of",
                text,
                host.call::<_, KeyOf>(PANEL, "key_of", named.clone())
                    .map(|_| ()),
            ),
            (
                "review_key",
                text,
                host.call::<_, bool>(PANEL, "review_key", named).map(|_| ()),
            ),
            (
                "adopt_key",
                text,
                host.press("adopt_key", "bob", text, now).map(|_| ()),
            ),
            (
                "dismiss_key",
                text,
                host.press("dismiss_key", "bob", text, now).map(|_| ()),
            ),
        ]);
    }
    let refused: Vec<_> = said
        .iter()
        .map(|(call, text, _)| {
            (
                *call,
                *text,
                Err::<(), _>(format!("{text:?} is not an app's name")),
            )
        })
        .collect();
    assert_eq!(said, refused);

    // NOBODY WAS ASKED, in any of it: not the host for a name (not for the good text beside a bad one either), not
    // the directory, not the person. AND NO TABLE WAS NAMED TO THE HOST, for a read or a write: so no row is kept
    // anywhere with the number 0 in an account's place or in an app's.
    assert_eq!(
        (
            host.named,
            host.queries.len(),
            host.asked.len(),
            host.tables.len()
        ),
        (0, 0, 0, 0)
    );
}

#[test]
fn a_call_refused_for_the_apps_text_has_not_asked_the_host_what_the_account_is_called() {
    let mut host = Host::start();
    // A hashed account that is registered: asked, the host would say its name.
    host.account(NAME, &published(0));
    let no_app = "Not A Name";
    // THE PANEL names the account by the text of its number and the app by a text that is no app's name: in the
    // two calls it shares with an app's plugin, and in its own press.
    let named = (NUMBER.to_string(), no_app.to_string());
    let said = [
        host.call::<_, KeyOf>(PANEL, "key_of", named.clone())
            .map(|_| ()),
        host.call::<_, bool>(PANEL, "review_key", named).map(|_| ()),
        host.press("adopt_key", NUMBER, no_app, "0000 0000 0000 0000")
            .map(|_| ()),
    ];
    // EACH IS REFUSED FOR THE APP'S TEXT, AND THE HOST WAS ASKED FOR NO NAME: a call reads both texts before it
    // asks anybody.
    assert_eq!(
        (said, host.named),
        (
            [(); 3].map(|_| Err(format!("{no_app:?} is not an app's name"))),
            0
        )
    );
}

#[test]
fn an_answer_kept_under_one_text_is_found_and_dismissed_under_the_other() {
    let first = published(0);
    let (one_key, two_key) = (plain(&first, "one"), plain(&first, "two"));
    for (one, other) in BOTH_WAYS {
        let mut host = Host::start();
        host.account(NAME, &first);
        let ask = host.key_of(one).unwrap().ask.expect("an ask");
        // The ask made under one text is the ask under the other: no second one is made.
        assert_eq!(host.key_of(other).unwrap().ask, Some(ask.clone()), "{one}");
        assert_eq!(host.asks.len(), 1, "{one}");
        // THE ACCOUNT'S OWN ANSWER, handed over under one text: the key in use under the other.
        host.opens_as = Some((key_kind::PLAIN, one_key.clone()));
        host.came(one, &answer_to(&ask, 1));
        let said = host.key_of(other).unwrap();
        assert_eq!(
            (said.state, &said.key[..]),
            (key_state::KEY, &one_key[..]),
            "{one}"
        );
        // The same bytes under the other text are not taken to the vault again.
        host.came(other, &answer_to(&ask, 1));
        assert_eq!(host.opened.len(), 1, "{one}");
        // ANOTHER ANSWER, under the other text: CHANGED under the first, and listed once by the NAME, with the key
        // that was in use (which an app's plugin is not told: the panel's list says it).
        host.opens_as = Some((key_kind::PLAIN, two_key.clone()));
        host.came(other, &answer_to(&ask, 2));
        let said = host.key_of(one).unwrap();
        assert_eq!(
            (said.state, said.changed, said.key.len()),
            (key_state::CHANGED, changed::ANSWER, 0),
            "{one}"
        );
        let listed = host.changed_keys();
        assert_eq!(listed.keys.len(), 1, "{one}");
        assert_eq!(
            (
                &listed.keys[0].account[..],
                &listed.keys[0].app[..],
                &listed.keys[0].was,
                listed.keys[0].answer
            ),
            (NAME, APP, &fingerprint(&one_key), true),
            "{one}"
        );
        // DISMISSED under one text: in use again under the other, and the dismissed bytes are not opened again
        // under either.
        assert_eq!(
            host.call::<_, bool>(
                PANEL,
                "dismiss_key",
                (one.to_string(), APP.to_string(), listed.keys[0].now.clone())
            ),
            Ok(true),
            "{one}"
        );
        let said = host.key_of(other).unwrap();
        assert_eq!(
            (said.state, &said.key[..]),
            (key_state::KEY, &one_key[..]),
            "{one}"
        );
        let opened = host.opened.len();
        host.came(other, &answer_to(&ask, 2));
        host.came(one, &answer_to(&ask, 2));
        assert_eq!(host.opened.len(), opened, "{one}");
        assert!(host.changed_keys().keys.is_empty(), "{one}");
        assert_eq!(
            (
                host.store.len("AnswerByNumber"),
                host.store.len("DifferingAnswerByNumber"),
                host.store.len("DismissedAnswerByNumber"),
                host.store.len("AskByNumber")
            ),
            (1, 0, 1, 1),
            "{one}"
        );
    }
}

#[test]
fn the_vaults_calls_are_named_by_the_accounts_name_whichever_text_was_handed_over() {
    let first = published(0);
    for text in [NAME, NUMBER] {
        let mut host = Host::start();
        host.account(NAME, &first);
        // THE ASK the vault makes for the account; THE OPENING of the account's answer; and THE ANSWER to the ask
        // that came in a message from the account.
        let ask = host.key_of(text).unwrap().ask.expect("an ask");
        host.opens_as = Some((key_kind::PLAIN, plain(&first, "one")));
        let answer = answer_to(&ask, 1);
        host.came(text, &answer);
        let theirs = vec![7u8; 49];
        let _: Option<Vec<u8>> = host
            .call(
                APP,
                "key_reply",
                (
                    text.to_string(),
                    APP.to_string(),
                    Some(theirs.clone()),
                    None::<Vec<u8>>,
                ),
            )
            .unwrap();
        // EACH OF THE THREE WAS HANDED THE ACCOUNT'S NAME, which is the one text the host reads its published key
        // by; the text of the number is handed to none.
        let (name, app) = (NAME.to_string(), APP.to_string());
        assert_eq!(
            (&host.asks, &host.opened, &host.answered),
            (
                &vec![(name.clone(), app.clone())],
                &vec![(name.clone(), app.clone(), ask, answer)],
                &vec![(name, app, theirs)]
            ),
            "{text}"
        );
    }
}

#[test]
fn the_person_is_asked_about_a_changed_row_of_an_app_under_either_text_and_by_the_name() {
    let first = published(0);
    let (one_key, two_key) = (plain(&first, "one"), plain(&first, "two"));
    for (one, other) in BOTH_WAYS {
        let mut host = Host::start();
        host.account(NAME, &first);
        // The account's row in the app, used under one text, is another now.
        host.row(NAME, &one_key);
        host.key_of(one).unwrap();
        host.row(NAME, &two_key);
        // THE APP HAS THE PERSON ASKED under the OTHER text, and the person says "Use the new key": the row that
        // was used under the first text is found, and the new one is taken over it.
        host.says = 1;
        assert_eq!(host.review_key(other), Ok(true), "{other}");
        // Asked once, about the account BY ITS NAME.
        assert_eq!(
            host.asked,
            [format!("{NAME}'s key in {APP} has changed")],
            "{other}"
        );
    }
}

#[test]
fn a_changed_row_of_an_app_is_listed_by_the_name_and_adopted_in_the_panel_under_either_text() {
    let first = published(0);
    let (one_key, two_key) = (plain(&first, "one"), plain(&first, "two"));
    for (one, other) in BOTH_WAYS {
        let mut host = Host::start();
        host.account(NAME, &first);
        // The account's row in the app, used under one text, is another now, and the app's plugin found that.
        host.row(NAME, &one_key);
        host.key_of(one).unwrap();
        host.row(NAME, &two_key);
        host.key_of(one).unwrap();
        // LISTED ONCE, by the account's NAME and the app's.
        assert_eq!(
            host.changed_keys().keys,
            [Changed {
                account: NAME.into(),
                app: APP.into(),
                was: fingerprint(&one_key),
                now: fingerprint(&two_key),
                answer: false,
            }],
            "{one}"
        );
        // THE PERSON ADOPTS IT in the panel under the OTHER text: the row is found, and the new one taken over it.
        assert_eq!(
            host.press("adopt_key", other, APP, &fingerprint(&two_key)),
            Ok(true),
            "{other}"
        );
    }
}

#[test]
fn a_changed_row_in_an_app_whose_number_is_hashed_is_asked_about_and_listed_by_the_apps_name() {
    let first = published(0);
    let (one_key, two_key) = (plain(&first, "one"), plain(&first, "two"));
    let mut host = Host::start();
    host.account("bob", &first);
    // THE APP IS AN ACCOUNT, and this one's number is hashed: registered under its name.
    host.registry.insert(number(OTHER), OTHER.to_string());
    let row = (number("bob"), number(OTHER));
    let key_of = |host: &mut Host| -> KeyOf {
        host.call(OTHER, "key_of", ("bob".to_string(), OTHER.to_string()))
            .unwrap()
    };
    // bob's row in that app, used by the app's plugin, is another now, and the plugin found that.
    host.rows.insert(row, one_key.clone());
    key_of(&mut host);
    host.rows.insert(row, two_key.clone());
    key_of(&mut host);
    // THE PANEL'S LIST: the note holds the app's NUMBER. The host says what the app is called, the directory is
    // asked about the app by that name (it answers no other text), and the key is listed by it.
    assert_eq!(
        host.changed_keys().keys,
        [Changed {
            account: "bob".into(),
            app: OTHER.into(),
            was: fingerprint(&one_key),
            now: fingerprint(&two_key),
            answer: false,
        }]
    );
}

#[test]
fn a_note_of_an_account_the_host_cannot_name_is_left_as_it_is_and_listed_again_once_it_can() {
    let (first, second) = (published(0), published(1));
    // (The host has no such call; or it has no name for the number, and answers the text of it.)
    for unnamed in [Names::NoCall, Names::Says(NUMBER)] {
        let mut host = Host::start();
        // The account's key changed, and the app's plugin found that: a note the person has not answered.
        host.account(NAME, &first);
        host.key_of(NAME).unwrap();
        host.account(NAME, &second);
        host.key_of(NAME).unwrap();
        // THE PANEL LISTS while the host cannot say what the account is called. The directory takes a name, so
        // it is not asked about the account, and NOTHING IS LISTED OF IT: not by its name, which nobody said,
        // and not by the text of its number.
        host.names = unnamed;
        assert_eq!(host.changed_keys().keys, Vec::<Changed>::new());
        // AND THE NOTE STAYS (only what the directory answered about an account erases its note): once the host
        // can say the name, the key is listed as before, for the person has not answered.
        host.names = Names::Registry;
        assert_eq!(
            host.changed_keys().keys,
            [Changed {
                account: NAME.into(),
                app: String::new(),
                was: fingerprint(&first),
                now: fingerprint(&second),
                answer: false,
            }]
        );
    }
}

#[test]
fn a_list_of_names_of_another_length_than_was_asked_is_refused_in_fixed_words() {
    // (No name at all; and the account's own name twice, of which the first alone would be the right answer.)
    for count in [0, 2] {
        let mut host = Host::start();
        host.account(NAME, &published(0));
        host.names = Names::Count(count);
        assert_eq!(
            host.key_of(NUMBER),
            Err(ANOTHER_LENGTH.to_string()),
            "{count}"
        );
    }
}

#[test]
fn no_name_is_read_from_a_list_of_another_length_where_the_changed_keys_are_listed() {
    let (first, second) = (published(0), published(1));
    let mut host = Host::start();
    host.account(NAME, &first);
    host.key_of(NAME).unwrap();
    host.account(NAME, &second);
    host.key_of(NAME).unwrap();
    // THE HOST ANSWERS TWO NAMES FOR THE ONE NUMBER ASKED, the first of them the account's own: read by its first
    // name the key would be listed. Nothing of the answer is read, and nothing is listed.
    host.names = Names::Count(2);
    assert_eq!(host.changed_keys().keys, Vec::<Changed>::new());
}

#[test]
fn nobody_signed_in_is_said_before_the_host_is_asked_for_a_name() {
    // (This host refuses to say a name with nobody signed in, in words of its own.)
    let mut host = Host::start_as("");
    host.account(NAME, &published(0));
    let refused = [
        host.key_of(NUMBER).unwrap_err(),
        host.review_key(NUMBER).unwrap_err(),
    ];
    for said in refused {
        assert!(said.starts_with("not-signed-in"), "{said}");
    }
}

#[test]
fn nobody_signed_in_is_said_before_a_text_of_the_call_is_read_to_its_number_at_the_edge() {
    let mut host = Host::start_as("");
    // A TEXT THAT IS NO ACCOUNT'S (with somebody signed in it is refused as that, at the call's edge), handed to the
    // app's two calls with nobody signed in, by the app's own plugin about its own app: each says that nobody is
    // signed in, and nothing of the text. (The APP'S text was read before: who may ask comes first, the next case.)
    let said = [
        host.key_of("Not A Name").map(|_| ()).unwrap_err(),
        host.review_key("Not A Name").map(|_| ()).unwrap_err(),
    ];
    assert!(
        said.iter().all(|words| words.starts_with("not-signed-in")),
        "{said:?}"
    );
}

#[test]
fn a_plugin_that_does_not_name_its_own_app_is_told_who_may_ask_with_nobody_signed_in_too() {
    let mut host = Host::start_as("");
    // AN APP'S PLUGIN THAT NAMES ANOTHER APP, AND ONE THAT HANDS OVER A TEXT THAT IS NO APP'S NAME, with nobody
    // signed in, in the two calls that answer an app about its own app.
    let said = ["chat", "Not A Name"].map(|app| {
        let named = ("bob".to_string(), app.to_string());
        [
            host.call::<_, KeyOf>(APP, "key_of", named.clone())
                .map(|_| ()),
            host.call::<_, bool>(APP, "review_key", named).map(|_| ()),
        ]
    });
    // EACH IS TOLD THAT THE APP MUST BE ITS OWN, in the words it is told with somebody signed in, and not that
    // nobody is signed in: who may ask is said first. THE TEXT THAT IS NO NAME IS TOLD THE SAME, and not that it is
    // no app's name: who may ask is said before a text is read at the call's edge.
    assert_eq!(
        said,
        [(); 2].map(|_| [(); 2].map(|_| Err(
            "an app's plugin is answered for its own app: the app is the one whose plugin calls"
                .to_string()
        )))
    );
}

#[test]
fn key_reply_says_who_may_ask_before_it_says_that_nobody_is_signed_in() {
    let mut host = Host::start_as("");
    // (Neither an ask nor an answer is handed over.)
    let none = None::<Vec<u8>>;
    // AN APP'S PLUGIN THAT NAMES ANOTHER APP, and one that hands over a text that is no app's name, with nobody
    // signed in.
    let others = ["chat", "Not A Name"].map(|app| {
        let handed = (
            "bob".to_string(),
            app.to_string(),
            none.clone(),
            none.clone(),
        );
        host.call::<_, Option<Vec<u8>>>(APP, "key_reply", handed)
    });
    // AND NAMING ITS OWN APP, with a text in the account's place that is no account's (with somebody signed in the
    // call is refused for the text).
    let handed = (
        "Not A Name".to_string(),
        APP.to_string(),
        none.clone(),
        none,
    );
    let own: Result<Option<Vec<u8>>, String> = host.call(APP, "key_reply", handed);
    // THE FIRST TWO ARE TOLD THAT THE APP MUST BE ITS OWN, in the words they are told with somebody signed in: who
    // may ask is said first, and a text that is no app's name is told the same. THE LAST IS TOLD THAT NOBODY IS
    // SIGNED IN, and nothing of the text: that is said before the account's text is read.
    assert_eq!(
        (
            others,
            own.map_err(|words| words.starts_with("not-signed-in"))
        ),
        ([(); 2].map(|_| Err(NOT_ITS_OWN.to_string())), Err(true))
    );
}

/// What a press of the panel came to with nobody signed in: whether it failed as `not-signed-in` (else what it
/// answered), and the tables that were named to the host for it.
fn pressed_by_nobody(method: &str, app: &str) -> (Result<bool, bool>, BTreeSet<String>) {
    let mut host = Host::start_as("");
    let said = host
        .press(method, NAME, app, &fingerprint(&published(0)))
        .map_err(|words| words.starts_with("not-signed-in"));
    (said, host.tables)
}

#[test]
fn adopt_key_with_nobody_signed_in_fails_as_that_before_any_table_is_read() {
    // (The account's own key, and its key in an app.)
    for app in ["", APP] {
        assert_eq!(
            pressed_by_nobody("adopt_key", app),
            (Err(true), BTreeSet::new()),
            "{app:?}"
        );
    }
}

#[test]
fn dismiss_key_with_nobody_signed_in_fails_as_that_before_any_table_is_read() {
    assert_eq!(
        pressed_by_nobody("dismiss_key", APP),
        (Err(true), BTreeSet::new())
    );
}

#[test]
fn dismiss_key_refuses_a_text_that_is_no_apps_name_in_the_words_every_call_has_for_it() {
    let mut host = Host::start();
    host.account("bob", &published(0));
    assert_eq!(
        host.press("dismiss_key", "bob", "Not A Name", "0000 0000 0000 0000"),
        Err(format!("{:?} is not an app's name", "Not A Name"))
    );
}

#[test]
fn the_names_of_the_accounts_of_one_call_are_asked_of_the_host_in_one_call() {
    let mut host = Host::start();
    host.account(NAME, &published(0));
    host.account(OTHER, &published(0));
    let other_number = AccountNumber::from_exact(OTHER).unwrap().to_string();
    // `roots_of`, handed the texts of two numbers: ONE call of the host for both names.
    let _: Vec<Entry> = host
        .call(APP, "roots_of", (vec![NUMBER.to_string(), other_number],))
        .unwrap();
    assert_eq!(host.named, 1);
}

#[test]
fn the_names_of_the_listed_accounts_are_asked_of_the_host_in_one_call() {
    let (first, second) = (published(0), published(1));
    let mut host = Host::start();
    // Two hashed accounts' keys changed, and the app's plugin found both.
    for name in [NAME, OTHER] {
        host.account(name, &first);
        host.key_of(name).unwrap();
        host.account(name, &second);
        host.key_of(name).unwrap();
    }
    // THE PANEL'S LIST: both, each by its name, and the host was asked ONCE for the two names.
    let named = host.named;
    let listed = host.changed_keys();
    let mut accounts: Vec<&str> = listed.keys.iter().map(|key| &key.account[..]).collect();
    accounts.sort();
    assert_eq!((accounts, host.named - named), (vec![OTHER, NAME], 1));
}

/// `count` HASHED ACCOUNTS, EACH WITH A NOTE OF ITS CHANGED KEY ON THIS DEVICE: registered, with the published key
/// `second` in the directory, and on the device (planted) the key this device used, `first`, and the note. Their
/// names, in the order of the alphabet.
fn noted(host: &mut Host, count: usize, first: &[u8], second: &[u8]) -> Vec<String> {
    let names: Vec<String> = (0..count)
        .map(|n| format!("long-hashed-account-{n:03}"))
        .collect();
    let mut rows = Vec::new();
    for name in &names {
        host.account(name, second);
        let account = AccountNumber::from_exact(name).unwrap();
        rows.push(kept(&Remembered {
            account,
            first_contact: first.to_vec(),
            block: 3,
        }));
        rows.push(kept(&ChangedSeen {
            account,
            app: NO_APP,
        }));
    }
    host.store.apply(&rows).unwrap();
    names
}

/// The accounts the panel's list says, in the order of the alphabet; or the words the list failed with.
fn listed_accounts(host: &mut Host) -> Result<Vec<String>, String> {
    let listed: ChangedKeys = host.call(PANEL, "changed_keys", ())?;
    let mut accounts: Vec<String> = listed.keys.into_iter().map(|key| key.account).collect();
    accounts.sort();
    Ok(accounts)
}

/// The most notes one page of the table holds: the library's bound, as the plugin walks by it.
const PAGE: usize = MAX_PAGE as usize;

// THE TWO CASES THAT FOLLOW take both bounds from the library, as the plugin does, so a change of either moves them
// along with it. They lean on one thing between the two, which does not compile otherwise: one more account than
// one call names is still one page, and a full page is more than one call names.
const _: () = assert!(MAX_ACCOUNT_NAMES < PAGE);

#[test]
fn more_noted_accounts_than_one_call_names_are_asked_in_two_calls_and_every_note_is_listed() {
    let (first, second) = (published(0), published(1));
    let mut host = Host::start();
    // ONE MORE hashed account with a note than one `account_names` names: they are one page of the table.
    let names = noted(&mut host, MAX_ACCOUNT_NAMES + 1, &first, &second);
    // EVERY NOTE IS LISTED, by its account's name; and the host was asked TWICE for the names, for the most one
    // call takes and then for the one that was left. (Each of the names is a hashed account's: a readable one
    // would not have been asked about.)
    assert_eq!(
        (listed_accounts(&mut host), host.names_asked),
        (Ok(names), vec![MAX_ACCOUNT_NAMES, 1])
    );
}

#[test]
fn a_second_page_of_notes_is_listed_too_and_each_page_asks_for_its_own_names() {
    let (first, second) = (published(0), published(1));
    let mut host = Host::start();
    // ONE MORE note than a page of the table holds.
    let names = noted(&mut host, PAGE + 1, &first, &second);
    // ALL ARE LISTED; and the host was asked for the names of each page by itself: for the first page in as many
    // calls as its notes need at the most one call takes (more than one), then once for the one on the second
    // page.
    let mut calls: Vec<usize> = vec![(); PAGE]
        .chunks(MAX_ACCOUNT_NAMES)
        .map(<[()]>::len)
        .collect();
    calls.push(1);
    assert_eq!(
        (listed_accounts(&mut host), host.names_asked),
        (Ok(names), calls)
    );
}

/// THE ROWS AS THEY WERE KEPT BEFORE, each under the name its table had then and with A TEXT in its key: what a
/// device that ran the plugin before still holds.
mod before {
    use psio::{PsszPack, PsszUnpack};

    #[derive(PsszPack, PsszUnpack)]
    pub struct AccountKey {
        pub account: String,
        pub first_contact: Vec<u8>,
        pub block: u32,
    }
    psibase_client_plugin::table!(AccountKey as "AccountKey", persistent, String, |row| row
        .account
        .clone());

    #[derive(PsszPack, PsszUnpack)]
    pub struct AppKey {
        pub account: String,
        pub app: String,
        pub kind: u8,
        pub key: Vec<u8>,
        pub block: u32,
    }
    psibase_client_plugin::table!(AppKey as "AppKey", persistent, (String, String), |row| (
        row.account.clone(),
        row.app.clone()
    ));

    #[derive(PsszPack, PsszUnpack)]
    pub struct ChangedKey {
        pub account: String,
        pub app: String,
    }
    psibase_client_plugin::table!(
        ChangedKey as "ChangedKey",
        persistent,
        (String, String),
        |row| (row.account.clone(), row.app.clone())
    );

    #[derive(PsszPack, PsszUnpack)]
    pub struct AskedBy {
        pub app: String,
        pub remembered: u32,
        pub full: bool,
    }
    psibase_client_plugin::table!(AskedBy as "AskedBy", persistent, String, |row| row
        .app
        .clone());

    /// The row of `Answer` and of `DifferingAnswer`.
    #[derive(PsszPack, PsszUnpack)]
    pub struct Answer {
        pub account: String,
        pub app: String,
        pub kind: u8,
        pub key: Vec<u8>,
        pub first_contact: Vec<u8>,
        pub answer: Vec<u8>,
        pub block: u32,
    }
    psibase_client_plugin::table!(Answer as "Answer", persistent, (String, String), |row| (
        row.account.clone(),
        row.app.clone()
    ));

    #[derive(PsszPack, PsszUnpack)]
    pub struct DismissedAnswer {
        pub account: String,
        pub app: String,
        pub kind: u8,
        pub key: Vec<u8>,
        pub first_contact: Vec<u8>,
        pub answer: Vec<u8>,
    }
    psibase_client_plugin::table!(
        DismissedAnswer as "DismissedAnswer",
        persistent,
        (String, String),
        |row| (row.account.clone(), row.app.clone())
    );

    #[derive(PsszPack, PsszUnpack)]
    pub struct Ask {
        pub account: String,
        pub app: String,
        pub first_contact: Vec<u8>,
        pub ask: Vec<u8>,
    }
    psibase_client_plugin::table!(Ask as "Ask", persistent, (String, String), |row| (
        row.account.clone(),
        row.app.clone()
    ));
}

/// The names the plugin's tables had before.
const BEFORE: [&str; 8] = [
    "AccountKey",
    "AppKey",
    "ChangedKey",
    "AskedBy",
    "Answer",
    "DifferingAnswer",
    "DismissedAnswer",
    "Ask",
];

/// The write that puts `row` in its table.
fn kept<R: Row>(row: &R) -> Write {
    Table::<R>::new().write(row)
}

/// WHAT A DEVICE HELD BEFORE of the account of these tests where it kept it as `text`, a row of each table that
/// names an account: ANOTHER KEY than the chain holds (`held`), a note of a changed key the person has not
/// answered (the account's own, and in the app), a row of the app, an answer in use, one that differs, one that
/// was dismissed, and an ask. Beside each write: the key THE NEW RULE keeps the same thing under.
fn held_before(text: &str, held: &[u8], first: &[u8]) -> Vec<(Write, Vec<u8>)> {
    let (account, app) = (text.to_string(), APP.to_string());
    let of = |name: &str| AccountNumber::from_exact(name).unwrap();
    let (own, no_app, in_app) = (
        psio::to_key(&of(NAME)),
        psio::to_key(&(of(NAME), NO_APP)),
        psio::to_key(&(of(NAME), of(APP))),
    );
    let (one_key, two_key) = (plain(held, "one"), plain(held, "two"));
    let answer = |key: &[u8]| before::Answer {
        account: account.clone(),
        app: app.clone(),
        kind: key_kind::PLAIN,
        key: key.to_vec(),
        first_contact: first.to_vec(),
        answer: vec![4; 66],
        block: 3,
    };
    vec![
        (
            kept(&before::AccountKey {
                account: account.clone(),
                first_contact: held.to_vec(),
                block: 3,
            }),
            own,
        ),
        (
            kept(&before::AppKey {
                account: account.clone(),
                app: app.clone(),
                kind: key_kind::PLAIN,
                key: one_key.clone(),
                block: 3,
            }),
            in_app.clone(),
        ),
        (
            kept(&before::ChangedKey {
                account: account.clone(),
                app: String::new(),
            }),
            no_app,
        ),
        (
            kept(&before::ChangedKey {
                account: account.clone(),
                app: app.clone(),
            }),
            in_app.clone(),
        ),
        (kept(&answer(&one_key)), in_app.clone()),
        // (The same row, kept in the table of the answers that differ.)
        (
            Write {
                table: "DifferingAnswer".into(),
                ..kept(&answer(&two_key))
            },
            in_app.clone(),
        ),
        (
            kept(&before::DismissedAnswer {
                account: account.clone(),
                app: app.clone(),
                kind: key_kind::PLAIN,
                key: two_key,
                first_contact: first.to_vec(),
                answer: vec![4; 66],
            }),
            in_app.clone(),
        ),
        (
            kept(&before::Ask {
                account,
                app,
                first_contact: first.to_vec(),
                ask: vec![6; 49],
            }),
            in_app,
        ),
    ]
}

#[test]
fn rows_kept_under_the_tables_old_names_are_not_read_and_not_changed_and_decide_nothing() {
    // (The chain holds the first key; the old rows hold the other.)
    let (first, other) = (published(0), published(1));
    let (one_key, two_key) = (plain(&first, "one"), plain(&first, "two"));
    let mut host = Host::start();
    host.account(NAME, &first);
    // WHAT A DEVICE HELD BEFORE (`held_before`), under each text a row was kept by: the name, and the text of the
    // number. AND EVERY ROW ONCE MORE UNDER THE VERY BYTES THE NEW RULE LOOKS UNDER (a text key is bytes too, and
    // of some text they are these): the row a table still read under its old name would find. And two apps that
    // are full, kept the same three ways.
    let mut planted = Vec::new();
    for text in [NAME, NUMBER] {
        for (write, new_key) in held_before(text, &other, &first) {
            if text == NAME {
                planted.push(Write {
                    key: new_key,
                    ..write.clone()
                });
            }
            planted.push(write);
        }
    }
    for app in [APP, "key-roots"] {
        let write = kept(&before::AskedBy {
            app: app.into(),
            remembered: MAX_REMEMBERED_BY_APP,
            full: true,
        });
        planted.push(Write {
            key: psio::to_key(&AccountNumber::from_exact(app).unwrap()),
            ..write.clone()
        });
        planted.push(write);
    }
    host.store.apply(&planted).unwrap();

    // THE PANEL LISTS: no key that changed, and no app that is full. The old notes and the old counts are not
    // gone through. (WHAT WAS GONE THROUGH is the table of the notes under its name of now: it was named to the
    // host for the walk, the one thing asked of the host about a table so far.)
    let listed: Result<ChangedKeys, String> = host.call(PANEL, "changed_keys", ());
    assert_eq!(
        (listed, host.tables.contains(ChangedSeen::NAME)),
        (Ok(ChangedKeys::default()), true)
    );

    // UNDER THE NEW NAMES THE DEVICE STARTS ANEW: a first contact, by the app's child of the key the chain holds
    // (read, the old rows would say CHANGED, or the app's old row, or its old answer), remembered (read, the old
    // count would say the app is full), with a new ask of the vault's (read, the old ask would ride).
    let mut ask = vec![1u8; 16];
    ask.extend_from_slice(&plain(&first, "eph"));
    assert_eq!(
        host.key_of(NAME).map(|said| (
            said.state,
            said.kind,
            said.key,
            said.unremembered,
            said.ask
        )),
        Ok((
            key_state::KEY,
            key_kind::FIRST_CONTACT,
            plain(&first, APP),
            false,
            Some(ask.clone())
        ))
    );

    // EVERY OTHER WAY INTO THE TABLES, gone through once: the account's answer is taken; another one differs, is
    // dismissed, and comes again; the account's key changes to the very key the old rows hold and is found,
    // listed and adopted; and the app has its key reviewed.
    host.opens_as = Some((key_kind::PLAIN, one_key));
    host.came(NAME, &answer_to(&ask, 1));
    host.opens_as = Some((key_kind::PLAIN, two_key.clone()));
    host.came(NUMBER, &answer_to(&ask, 2));
    host.press("dismiss_key", NAME, APP, &fingerprint(&two_key))
        .unwrap();
    host.came(NAME, &answer_to(&ask, 2));
    host.account(NAME, &other);
    host.key_of(NUMBER).unwrap();
    host.changed_keys();
    host.press("adopt_key", NUMBER, "", &fingerprint(&other))
        .unwrap();
    host.review_key(NAME).unwrap();
    // NO TABLE OF AN OLD NAME WAS NAMED TO THE HOST in any of it, for a read, a walk or a write; and every old
    // row, the notes the person had not answered among them, is byte for byte what it was.
    let named: Vec<&str> = BEFORE
        .into_iter()
        .filter(|table| host.tables.contains(*table))
        .collect();
    let touched: Vec<&str> = planted
        .iter()
        .filter(|write| host.store.get(&write.table, &write.key).unwrap() != write.value)
        .map(|write| &write.table[..])
        .collect();
    assert_eq!((named, touched), (Vec::<&str>::new(), Vec::<&str>::new()));
}

/// WHAT A DEVICE HELD BEFORE IN THE TABLES `tables` (their old names): those of `held_before`'s rows, planted as the
/// case above plants all of them, under the account's name, under the text of its number, and once more under the
/// very bytes the new rule looks under.
fn plant_before(host: &mut Host, held: &[u8], first: &[u8], tables: &[&str]) {
    let mut planted = Vec::new();
    for text in [NAME, NUMBER] {
        for (write, new_key) in held_before(text, held, first) {
            if !tables.contains(&&write.table[..]) {
                continue;
            }
            if text == NAME {
                planted.push(Write {
                    key: new_key,
                    ..write.clone()
                });
            }
            planted.push(write);
        }
    }
    host.store.apply(&planted).unwrap();
}

/// What `key_of` says to seal to: the state, the kind of key, and the key.
fn sealed_to(said: Result<KeyOf, String>) -> Result<(u8, u8, Vec<u8>), String> {
    said.map(|said| (said.state, said.kind, said.key))
}

// WHAT STARTS ANEW ON A DEVICE THAT RAN THE PLUGIN BEFORE, case by case (`CONTRACT-NOTES.md`, "The tables on the
// device"): what the device held is under the old names, where nothing reads it, and this is what `key_of` answers.

#[test]
fn a_changed_key_the_person_refused_before_is_used_as_a_first_contact() {
    let (was, now) = (published(1), published(0));
    let mut host = Host::start();
    host.account(NAME, &now);
    // BEFORE: this device used another key of the account's than the chain holds, found that, and the person said
    // "Do not use the new key". That wrote nothing: the refusal WAS the remembered key and its note.
    plant_before(&mut host, &was, &now, &["AccountKey", "ChangedKey"]);
    // NOW the key the chain holds is used, as a first contact.
    assert_eq!(
        sealed_to(host.key_of(NAME)),
        Ok((key_state::KEY, key_kind::FIRST_CONTACT, plain(&now, APP)))
    );
}

#[test]
fn a_changed_row_in_an_app_the_person_refused_before_is_used() {
    let first = published(0);
    let two_key = plain(&first, "two");
    let mut host = Host::start();
    host.account(NAME, &first);
    // BEFORE: this device used the account's row `one` in the app, the row became another, and the person refused
    // that one. Again only the remembered row and its note said so.
    plant_before(
        &mut host,
        &first,
        &first,
        &["AccountKey", "AppKey", "ChangedKey"],
    );
    host.row(NAME, &two_key);
    // NOW the row the chain holds is used.
    assert_eq!(
        sealed_to(host.key_of(NAME)),
        Ok((key_state::KEY, key_kind::PLAIN, two_key))
    );
}

#[test]
fn an_answer_the_person_dismissed_before_is_used_once_the_account_says_it_again() {
    let first = published(0);
    let two_key = plain(&first, "two");
    let mut host = Host::start();
    host.account(NAME, &first);
    // BEFORE: the account's own answer `one` was the key in use in the app (which has no published row); the
    // account then said `two`, and the person DISMISSED that.
    plant_before(
        &mut host,
        &first,
        &first,
        &["AccountKey", "Answer", "DismissedAnswer", "Ask"],
    );
    // NOW the app's plugin is answered the first-contact child with a new ask, and the account answers that ask
    // with the key that was dismissed.
    let ask = host.key_of(NAME).unwrap().ask.expect("an ask");
    host.opens_as = Some((key_kind::PLAIN, two_key.clone()));
    host.came(NAME, &answer_to(&ask, 2));
    // THE DISMISSED KEY IS THE KEY IN USE.
    assert_eq!(
        sealed_to(host.key_of(NAME)),
        Ok((key_state::KEY, key_kind::PLAIN, two_key))
    );
}

#[test]
fn an_answer_that_differed_and_was_shown_before_no_longer_withholds_the_key() {
    let first = published(0);
    let mut host = Host::start();
    host.account(NAME, &first);
    // BEFORE: the account's answer `one` was in use; another, `two`, differed and WAS SHOWN in the panel, not yet
    // chosen. Meanwhile `key_of` answered CHANGED, with no key.
    plant_before(
        &mut host,
        &first,
        &first,
        &[
            "AccountKey",
            "Answer",
            "DifferingAnswer",
            "ChangedKey",
            "Ask",
        ],
    );
    // NOW it answers a key: the first-contact child of the key the chain holds.
    assert_eq!(
        sealed_to(host.key_of(NAME)),
        Ok((key_state::KEY, key_kind::FIRST_CONTACT, plain(&first, APP)))
    );
}

#[test]
fn an_answer_that_differed_before_where_the_app_has_a_row_gives_way_to_the_row_and_no_ask_is_made()
{
    let first = published(0);
    let row = plain(&first, "one");
    let mut host = Host::start();
    host.account(NAME, &first);
    // BEFORE: an ask was made for the account; the account published a row in the app, `one`, and this device
    // used it; the account's answer to the ask then said ANOTHER key, `two`. That differed and WAS SHOWN in the
    // panel, and `key_of` answered CHANGED with no key.
    plant_before(
        &mut host,
        &first,
        &first,
        &[
            "AccountKey",
            "AppKey",
            "DifferingAnswer",
            "ChangedKey",
            "Ask",
        ],
    );
    host.row(NAME, &row);
    // NOW it answers the app's published row, AND NO ASK: one is made only while the key is the first-contact
    // child. The vault was asked for none.
    let said = host
        .key_of(NAME)
        .map(|said| (said.state, said.kind, said.key, said.ask));
    assert_eq!(
        (said, host.asks.len()),
        (Ok((key_state::KEY, key_kind::PLAIN, row, None)), 0)
    );
}

#[test]
fn the_directorys_own_view_asking_about_an_app_is_given_no_ask() {
    let first = published(0);
    let mut host = Host::start();
    host.account("bob", &first);
    // THE PANEL asks what to seal to for bob in the app, on a device that never used his key: the first-contact
    // child, as the app's own plugin would be answered.
    let said: KeyOf = host
        .call(PANEL, "key_of", ("bob".to_string(), APP.to_string()))
        .unwrap();
    // AND NO ASK: an ask is made for the app whose plugin or view asks about its own app, and the directory's view
    // is no app's. The vault was asked for none.
    assert_eq!(
        (said.state, said.kind, said.ask, host.asks.len()),
        (key_state::KEY, key_kind::FIRST_CONTACT, None, 0)
    );
}

#[test]
fn the_directorys_own_view_is_given_no_ask_about_its_own_app_either() {
    let first = published(0);
    let mut host = Host::start();
    host.account("bob", &first);
    // THE PANEL has asked about bob in an app before: this device uses his key, and that is counted under the
    // directory, whose view asked.
    let _: KeyOf = host
        .call(PANEL, "key_of", ("bob".to_string(), APP.to_string()))
        .unwrap();
    let before = host.store.clone();
    // NOW IT ASKS ABOUT HIM IN THE APP `key-roots`, the directory's own. The answer is the first-contact child
    // there too (the directory holds no row of bob's under that name).
    let said: KeyOf = host
        .call(PANEL, "key_of", ("bob".to_string(), SERVICE.to_string()))
        .unwrap();
    // AND NO ASK, though the app it names is the one its own asks are counted under: the view is no app's plugin,
    // whatever app it names. The vault was asked for none; AND THE DEVICE HOLDS WHAT IT HELD: no ask was written,
    // and the count kept under `key-roots` is what it was.
    assert_eq!(
        (
            said.state,
            said.kind,
            said.key,
            said.ask,
            host.asks.len(),
            &host.store
        ),
        (
            key_state::KEY,
            key_kind::FIRST_CONTACT,
            plain(&first, SERVICE),
            None,
            0,
            &before
        )
    );
}

#[test]
fn key_reply_refuses_the_directorys_own_view_about_its_own_app_too() {
    let first = published(0);
    let mut host = Host::start();
    host.account("bob", &first);
    // THIS DEVICE USES BOB'S KEY (the panel asked about him in an app), AND IT HOLDS AN ASK MADE FOR HIM IN THE APP
    // `key-roots` (put there by hand: no request of the view makes one). The vault would open an answer to it.
    let _: KeyOf = host
        .call(PANEL, "key_of", ("bob".to_string(), APP.to_string()))
        .unwrap();
    let made = vec![7u8; 49];
    host.store
        .apply(&[kept(&AskMade {
            account: AccountNumber::from_exact("bob").unwrap(),
            app: AccountNumber::from_exact(SERVICE).unwrap(),
            first_contact: first.clone(),
            ask: made.clone(),
        })])
        .unwrap();
    host.opens_as = Some((key_kind::PLAIN, plain(&first, "one")));
    let before = host.store.clone();
    // THE VIEW NAMES THE APP `key-roots`, which is what its own address reads as: once with an ask handed over,
    // once with an answer that names the ask this device holds.
    let (theirs, answer) = (Some(vec![3u8; 49]), Some(answer_to(&made, 1)));
    let handed = [(theirs, None), (None, answer)];
    let said = handed.map(|(ask, answer)| {
        host.call::<_, Option<Vec<u8>>>(
            PANEL,
            "key_reply",
            ("bob".to_string(), SERVICE.to_string(), ask, answer),
        )
    });
    // REFUSED BOTH TIMES, in the words of any caller that does not hand over for its own app: the view is no app's
    // plugin, whatever app it names. THE VAULT WAS CALLED FOR NEITHER (not to answer the ask, not to open the
    // answer), AND THE DEVICE HOLDS WHAT IT HELD.
    assert_eq!(
        (said, host.answered.len(), host.opened.len(), &host.store),
        ([(); 2].map(|_| Err(NOT_ITS_OWN.to_string())), 0, 0, &before)
    );
}

#[test]
fn key_reply_refuses_the_directorys_own_view_in_the_same_words_with_nobody_signed_in() {
    let mut host = Host::start_as("");
    // THE VIEW NAMES THE APP `key-roots` WITH NOBODY SIGNED IN. (Neither an ask nor an answer is handed over.)
    let said: Result<Option<Vec<u8>>, String> = host.call(
        PANEL,
        "key_reply",
        (
            "bob".to_string(),
            SERVICE.to_string(),
            None::<Vec<u8>>,
            None::<Vec<u8>>,
        ),
    );
    // REFUSED AS NO APP'S PLUGIN, in the words it is refused in with somebody signed in, and not told that nobody is
    // signed in: the refusal is the call's first decision.
    assert_eq!(said, Err(NOT_ITS_OWN.to_string()));
}

#[test]
fn key_reply_asks_the_host_nothing_for_the_directorys_own_view() {
    let mut host = Host::start();
    // (A hashed account, handed over by the text of its number: a call that reads on has the host say its name.)
    host.account(NAME, &published(0));
    // THE VIEW hands over an ask and an answer for it, naming the app `key-roots`.
    let said: Result<Option<Vec<u8>>, String> = host.call(
        PANEL,
        "key_reply",
        (
            NUMBER.to_string(),
            SERVICE.to_string(),
            Some(vec![3u8; 49]),
            Some(vec![5u8; 66]),
        ),
    );
    // REFUSED, AND THE HOST WAS ASKED NOTHING FOR IT. Every call this host answers is kept in one of these: no table
    // was named to it (for a read, a walk or a write), the directory was not asked, no name was asked for, the
    // person was asked nothing, and the vault was called for nothing.
    assert_eq!(
        (
            said,
            host.tables.len(),
            host.queries.len(),
            host.named,
            host.asked.len(),
            host.asks.len(),
            host.answered.len(),
            host.opened.len()
        ),
        (Err(NOT_ITS_OWN.to_string()), 0, 0, 0, 0, 0, 0, 0)
    );
}

#[test]
fn key_reply_tells_the_directorys_own_view_by_who_sent_and_not_by_the_app_that_is_named() {
    let mut host = Host::start();
    host.account("bob", &published(0));
    // (An ask that came in a message from bob.)
    let theirs = vec![3u8; 49];
    let mut hands_over = |from: &str, app: &str| {
        host.call::<_, Option<Vec<u8>>>(
            from,
            "key_reply",
            (
                "bob".to_string(),
                app.to_string(),
                Some(theirs.clone()),
                None::<Vec<u8>>,
            ),
        )
    };
    // SENT BY THE DIRECTORY'S OWN VIEW, naming another app than `key-roots`: refused.
    let by_the_view = hands_over(PANEL, APP);
    // NOT SENT BY THAT VIEW, naming the app `key-roots`: the sender is the address of the directory's own plugin,
    // which sends requests to the host alone. It is the one sender that a rule by the app's name would answer
    // otherwise: NOT REFUSED, and given the vault's answer to the ask.
    let by_another = hands_over(SERVICE, SERVICE);
    assert_eq!(
        (by_the_view, by_another, &host.answered),
        (
            Err(NOT_ITS_OWN.to_string()),
            Ok(Some(vec![5u8; 66])),
            &vec![("bob".to_string(), SERVICE.to_string(), theirs)]
        )
    );
}

#[test]
fn key_reply_refuses_the_directorys_own_view_whatever_text_is_in_the_apps_place() {
    let mut host = Host::start();
    host.account("bob", &published(0));
    // THE VIEW hands over a text that is no app's name in the app's place. (The four calls in which it may name an
    // app tell it that the text is no app's name: the case of the texts refused at the edge, above.)
    let said: Result<Option<Vec<u8>>, String> = host.call(
        PANEL,
        "key_reply",
        (
            "bob".to_string(),
            "Not A Name".to_string(),
            None::<Vec<u8>>,
            None::<Vec<u8>>,
        ),
    );
    // HERE IT IS REFUSED AS NO APP'S PLUGIN, in the words of any caller that does not hand over for its own app, and
    // is not told that the text is no name: `key_reply` is no call of the view's, whatever is in the app's place.
    assert_eq!(said, Err(NOT_ITS_OWN.to_string()));
}

/// A broker carries a view's request to its own app's plugin and to no other, so no host hands the directory's
/// plugin a request from `notes/view`: the case holds the plugin's own rule, whatever a host delivers.
#[test]
fn an_apps_own_view_hands_over_in_key_reply_as_its_plugin_does() {
    let mut host = Host::start();
    host.account("bob", &published(0));
    // THE VIEW OF THE APP hands over an ask that came in a message from bob, naming its own app.
    let theirs = vec![3u8; 49];
    let said: Result<Option<Vec<u8>>, String> = host.call(
        "notes/view",
        "key_reply",
        (
            "bob".to_string(),
            APP.to_string(),
            Some(theirs.clone()),
            None::<Vec<u8>>,
        ),
    );
    // THE VAULT'S ANSWER TO IT, to put in the message being sent: a view of an app is the app, as its plugin is.
    // (This host's vault answers every ask with these bytes.)
    assert_eq!(
        (said, &host.answered),
        (
            Ok(Some(vec![5u8; 66])),
            &vec![("bob".to_string(), APP.to_string(), theirs)]
        )
    );
}

#[test]
fn the_user_is_the_user_under_either_text() {
    let first = published(0);
    for own in [NAME, NUMBER] {
        // The host signs the account in by its name.
        let mut host = Host::start_as(NAME);
        host.account(NAME, &first);
        host.account("bob", &first);
        // NO ASK about one's own account, and its own ask is answered by nobody.
        let said = host.key_of(own).unwrap();
        assert_eq!((said.state, said.ask), (key_state::KEY, None), "{own}");
        assert!(host.asks.is_empty(), "{own}");
        let reply: Result<Option<Vec<u8>>, String> = host.call(
            APP,
            "key_reply",
            (
                own.to_string(),
                APP.to_string(),
                Some(vec![7u8; 49]),
                None::<Vec<u8>>,
            ),
        );
        assert_eq!(reply, Ok(None), "{own}");
        assert!(host.answered.is_empty(), "{own}");
        // (Somebody else is asked and answered.)
        assert!(host.key_of("bob").unwrap().ask.is_some(), "{own}");
        let reply: Result<Option<Vec<u8>>, String> = host.call(
            APP,
            "key_reply",
            (
                "bob".to_string(),
                APP.to_string(),
                Some(vec![7u8; 49]),
                None::<Vec<u8>>,
            ),
        );
        assert_eq!(reply, Ok(Some(vec![5u8; 66])), "{own}");
    }
}

#[test]
fn the_roots_of_an_account_are_asked_by_its_name_and_answered_under_the_text_asked() {
    let mut host = Host::start();
    host.account(NAME, &published(0));
    for text in [NAME, NUMBER] {
        let said: Vec<Entry> = host
            .call(APP, "roots_of", (vec![text.to_string()],))
            .unwrap();
        assert_eq!(
            said,
            vec![Entry {
                account: text.into(),
                state: state::NO_ROOTS,
                ..Entry::default()
            }],
            "{text}"
        );
    }
    assert_eq!(host.asked_about(), [NAME, NAME]);
    // A number nobody registered: no account, and nothing is asked.
    let nobody = AccountNumber::from_exact(OTHER).unwrap().to_string();
    assert!(nobody.starts_with('#'));
    let said: Vec<Entry> = host
        .call(APP, "roots_of", (vec![nobody.clone(), NAME.to_string()],))
        .unwrap();
    assert_eq!(
        said,
        vec![
            Entry {
                account: nobody,
                state: state::NO_ACCOUNT,
                ..Entry::default()
            },
            Entry {
                account: NAME.into(),
                state: state::NO_ROOTS,
                ..Entry::default()
            }
        ]
    );
    assert_eq!(host.asked_about(), [NAME, NAME, NAME]);
}
