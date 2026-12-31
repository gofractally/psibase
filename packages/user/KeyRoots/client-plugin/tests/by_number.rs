//! AN ACCOUNT IS ITS NUMBER, whichever of its texts an app's plugin hands
//! over: a hashed account's name, or the text of its number (`#` and 13
//! characters). What the device remembers of an account is found under
//! either, so a key that changed is said CHANGED under either; and the
//! directory's service is asked by the account's registered NAME, which is
//! the one text it takes.
//!
//! The host played here is one device signed in as `alice`. Its node
//! answers by the rules of the directory's query service as they are
//! written there (`query-service/src/lib.rs`, `checked_name`, `keysOf`,
//! `rootsOf`): a `#` text of a hashed account is refused, a hashed name
//! that is not the registered spelling is refused, and a name nobody has is
//! `no-account`. Its `account_names` answers as `host::account_names` says
//! a host does: the registered spelling, else the text of the number.

use key_roots_client_api::{
    changed, fingerprint, first_contact_key, key_kind, key_state, state, ChangedKeys, Entry, KeyOf,
};
use key_roots_client_plugin::__dispatcher as plugin;
use psibase::AccountNumber;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{MadeAsk, OpenedAnswer};
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;
use std::collections::BTreeMap;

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
}

struct Host {
    store: Store,
    /// THE REGISTRY: a hashed account's number, and the spelling it is registered under.
    registry: BTreeMap<u64, String>,
    /// THE DIRECTORY: an account's number, and its published key.
    chain: BTreeMap<u64, Vec<u8>>,
    names: Names,
    /// Every query the plugin had the host make of its service, in order.
    queries: Vec<String>,
    /// How often `account_names` was asked.
    named: usize,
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
            registry: BTreeMap::new(),
            chain: BTreeMap::new(),
            names: Names::Registry,
            queries: Vec::new(),
            named: 0,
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
            // (One account a query here, and nobody has roots.)
            assert_eq!(quoted.len(), 3, "the plugin asked its service: {text}");
            let account = quoted[1];
            return match self.checked(account) {
                Err(words) => refused(words),
                Ok(id) => format!(
                    r#"{{"data":{{"rootsOf":[{{"account":"{account}","state":"{}","roots":null}}]}}}}"#,
                    if self.exists(id) {
                        "no-roots"
                    } else {
                        "no-account"
                    }
                ),
            };
        }
        assert!(
            text.starts_with("query { keysOf(accounts: [\"") && quoted.len() == 5,
            "the plugin asked its service: {text}"
        );
        let account = quoted[1];
        let id = match self.checked(account) {
            Ok(id) => id,
            Err(words) => return refused(words),
        };
        let (state, first) = match self.chain.get(&id.value) {
            Some(first) => ("first-contact", hex(first)),
            None if self.exists(id) => ("no-keys", String::new()),
            None => ("no-account", String::new()),
        };
        format!(
            r#"{{"data":{{"keysOf":[{{"account":"{account}","state":"{state}","kind":0,"key":"","firstContact":"{first}"}}]}}}}"#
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
                        if let Names::NoCall = self.names {
                            refuse("no such method: account_names");
                            continue;
                        }
                        let names: Vec<String> = a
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
        assert_eq!(host.store.len("AccountKey"), 1, "{one}");
        // The same key under the other text is the same key, and nothing more is remembered.
        let again = host.key_of(other).unwrap();
        assert_eq!(
            (again.state, &again.key[..]),
            (key_state::KEY, &plain(&first, APP)[..]),
            "{other}"
        );
        assert_eq!(host.store.len("AccountKey"), 1, "{other}");
        // THE KEY CHANGES. Under the OTHER text it is not a first contact: CHANGED, and no key. (What it was is not
        // an app's plugin's to be told: the panel's list below says it.)
        host.account(NAME, &second);
        let said = host.key_of(other).unwrap();
        assert_eq!(
            (said.state, said.changed, said.key.len()),
            (key_state::CHANGED, changed::ACCOUNT, 0),
            "remembered as {one}, asked as {other}"
        );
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
        assert_eq!(host.store.len("ChangedKey"), 1, "{one}");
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
        assert_eq!(host.store.len("AccountKey"), 1, "{one}");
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
    // (To the account, and to nobody else: another account's box of the same is another box.)
    host.account(OTHER, &first);
    assert_ne!(seal(&host.key_of(OTHER).unwrap()), Ok(sealed));
}

#[test]
fn a_number_nobody_registered_is_no_account_as_a_name_nobody_has_is() {
    let mut host = Host::start();
    // What the service says of a NAME nobody has.
    let by_name = host.key_of(NAME).unwrap();
    assert_eq!(
        (by_name.state, by_name.key.len()),
        (key_state::NO_ACCOUNT, 0)
    );
    assert_eq!(host.asked_about(), [NAME]);
    // THE SAME of the number's text, for which the host has no name: and the service is asked nothing.
    let by_number = host.key_of(NUMBER).unwrap();
    assert_eq!(
        (by_number.state, by_number.key.len(), &by_number.account[..]),
        (key_state::NO_ACCOUNT, 0, NUMBER)
    );
    assert_eq!(host.asked_about(), [NAME]);
    // A HOST THAT CANNOT SAY what an account is called: the same, though the account is there.
    host.account(NAME, &published(0));
    host.names = Names::NoCall;
    let said = host.key_of(NUMBER).unwrap();
    assert_eq!((said.state, said.key.len()), (key_state::NO_ACCOUNT, 0));
    assert_eq!(host.asked_about(), [NAME]);
    // Nothing was remembered, and nothing is listed.
    assert_eq!(host.store.len("AccountKey"), 0);
    assert!(host.changed_keys().keys.is_empty());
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
    assert_eq!(host.store.len("AccountKey"), 0);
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
    assert_eq!(host.store.len("AccountKey"), 0);
}

#[test]
fn what_is_no_account_and_a_numbered_account_are_refused_as_they_were() {
    let mut host = Host::start();
    host.account("bob", &published(0));
    for text in [
        "bob+1",
        "Bob",
        "",
        "#",
        "#lahl5g6q6hxia+1",
        "b ob",
        "#LAHL5G6Q6HXIA",
    ] {
        let said = host.key_of(text);
        assert_eq!(
            said,
            Err(format!("{text:?} is not an account name")),
            "{text:?}"
        );
    }
    assert!(host.asked_about().is_empty());
    assert_eq!(host.named, 0);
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
                host.store.len("Answer"),
                host.store.len("DifferingAnswer"),
                host.store.len("DismissedAnswer"),
                host.store.len("Ask")
            ),
            (1, 0, 1, 1),
            "{one}"
        );
    }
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
