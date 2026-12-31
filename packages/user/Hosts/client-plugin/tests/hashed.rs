//! The registry for an account whose name does not fit its number.
//!
//! gofractally/psibase#2718 (item 9). An account is a NUMBER. A name that
//! does not fit the number is hashed: the number's own text is `#` and 13
//! characters, and is never the name. The registry's query service writes
//! an account as the text of its number (a host's row, an account's list
//! of hosts, the claimants of a domain); a caller names an account by its
//! name, or by the text the registry gave it. Whether a row is the one
//! asked about is therefore said by comparing numbers, and the text of a
//! number is an account's text like a name is.
//!
//! No node and no broker: a host is played here, with a registry that
//! answers as `packages/user/Hosts/query-service` does. Each test names
//! the fault it is there to catch.

use hosts_client_api::{Cap, Host};
use hosts_client_plugin::__dispatcher as plugin;
use hosts_client_plugin::{host_query, read_accounts};
use psibase::AccountNumber;
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::{method, MethodNumber};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};

/// The names of issue 2718's rule: one that is hashed, one that reads back.
const HASHED: &str = "tkbznonku";
const READABLE: &str = "tkaghnhqw";
/// Another account whose name is hashed.
const OTHER_HASHED: &str = "mhcfhrdpw";

fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap()
}

/// An account as the registry's query service writes it: the text of its
/// number.
fn written(name: &str) -> String {
    account(name).to_string()
}

/// What the tests below take of the three names, asked of the names coder
/// (this is about the tests' own names, and says nothing of the plugin).
fn the_names_are_what_the_tests_take_them_for() {
    for name in [HASHED, OTHER_HASHED] {
        assert!(account(name).is_hashed(), "{name} is to be hashed");
        assert!(
            written(name).starts_with('#') && written(name) != name,
            "{name} is written {}",
            written(name)
        );
        // (The text of a hashed number is no NAME: a rule for names refuses it.)
        assert!(!psibase_names::is_account_name(&written(name)));
        assert_eq!(account(&written(name)), account(name));
    }
    assert!(!account(READABLE).is_hashed(), "{READABLE} is to read back");
    assert_eq!(written(READABLE), READABLE);
    assert_ne!(account(HASHED), account(OTHER_HASHED));
}

/// What the registry on the person's node has.
#[derive(Default)]
struct Registry {
    /// The registered hosts, by name.
    hosts: Vec<&'static str>,
    /// An account's own list of hosts.
    lists: Vec<(&'static str, Vec<&'static str>)>,
    /// The accounts that claim a domain.
    claims: Vec<(&'static str, Vec<&'static str>)>,
    /// A node that answers `host` with THIS account's row, whoever was
    /// asked about.
    answers_with: Option<&'static str>,
}

/// The value of the argument `name` in a query's text.
fn argument(query: &str, name: &str) -> String {
    let from = query
        .find(&format!("{name}: \""))
        .unwrap_or_else(|| panic!("{query}: no {name}"))
        + name.len()
        + 3;
    query[from..from + query[from..].find('"').unwrap()].to_string()
}

impl Registry {
    /// A host's row as the query service writes it (`node`, `HostNode`):
    /// its account is the text of the row's number.
    fn row(of: AccountNumber) -> Value {
        json!({
            "account": of.to_string(), "name": format!("Host {}", of.value), "pitch": "p", "props": ["a"],
            "about": "t", "services": ["files"], "countries": ["US"], "domains": ["psinet.example"],
            "hostKey": "03657ea61ff28bbaf0d4651cb9b6e7d6d4c4274ac73d1bdc133bb9a708841ae4fc",
            "storagePrice": "8000", "netPrice": "200", "cpuPrice": "4", "creditLimit": "20000",
            "since": 1795342530u32, "rating": {"reviews": 3, "tenths": 43, "bars": [2, 0, 1, 0, 0]},
            "primary": 7, "listed": 9, "producer": false
        })
    }

    /// The answer to one of the plugin's queries. An account in a query is
    /// read as the service reads it (`AccountNumber::from_exact`): a name
    /// and the text of its number say the same account.
    fn answer(&self, query: &str) -> String {
        let texts = |names: &[&str]| -> Vec<String> { names.iter().map(|n| written(n)).collect() };
        let data = if query.contains(" host(account:") {
            let asked = account(&argument(query, "account"));
            let row = match self.answers_with {
                Some(other) => Self::row(account(other)),
                None if self.hosts.iter().any(|h| account(h) == asked) => Self::row(asked),
                None => Value::Null,
            };
            json!({ "host": row })
        } else if query.contains(" hostsOf(account:") {
            let asked = account(&argument(query, "account"));
            let list = self.lists.iter().find(|(who, _)| account(who) == asked);
            json!({ "hostsOf": list.map(|(_, hosts)| texts(hosts)).unwrap_or_default() })
        } else if query.contains(" claimants(domain:") {
            let domain = argument(query, "domain");
            let list = self.claims.iter().find(|(d, _)| *d == domain);
            json!({ "claimants": list.map(|(_, hosts)| texts(hosts)).unwrap_or_default() })
        } else if query.contains(" deposit(account:") {
            // (`deposit` hands back the two texts it was asked with: `Deposit { account, host, .. }`.)
            json!({ "deposit": {
                "account": argument(query, "account"), "host": argument(query, "host"), "cap": "700",
                "capLower": "0", "capLowerFrom": 0, "month": 202612, "drawnThisMonth": "250"
            } })
        } else {
            panic!("the plugin asked the registry {query}");
        };
        json!({ "data": data }).to_string()
    }
}

thread_local! {
    static NEXT: Cell<u64> = const { Cell::new(10) };
    /// The queries the plugin had the host ask, in order.
    static ASKED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// The actions the plugin had the host submit: (the method's number, packed arguments).
    static SUBMITTED: RefCell<Vec<(MethodNumber, Vec<u8>)>> = const { RefCell::new(Vec::new()) };
}

fn sign_in(user: &str) {
    broker::reset();
    ASKED.with(|a| a.borrow_mut().clear());
    SUBMITTED.with(|s| s.borrow_mut().clear());
    broker::login(
        plugin,
        user,
        "hosts",
        "0707070707070707070707070707070707070707070707070707070707070707",
    );
}

fn asked() -> Vec<String> {
    ASKED.with(|a| std::mem::take(&mut *a.borrow_mut()))
}

fn submitted() -> Vec<(MethodNumber, Vec<u8>)> {
    SUBMITTED.with(|s| std::mem::take(&mut *s.borrow_mut()))
}

/// A call of the Hosts app's own page, with the host's part served: a
/// query is answered by `registry`, a transaction is recorded and applied.
fn call(registry: &Registry, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
    let request = NEXT.with(|n| n.replace(n.get() + 1));
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request,
            from: "hosts/view".to_string(),
            origin: Some("hosts".to_string()),
            method: method.to_string(),
            body,
            ..Envelope::default()
        },
        plugin,
    );
    for _ in 0..100 {
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(request) {
                return if envelope.method == OK {
                    Ok(envelope.body)
                } else {
                    Err(String::from_utf8_lossy(&envelope.body).to_string())
                };
            }
            if envelope.in_reply_to.is_some() || envelope.request == 0 {
                continue;
            }
            match (envelope.to.as_str(), envelope.method.as_str()) {
                (HOST, "query") => {
                    let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                    let query = String::from_utf8(a.request.body).unwrap();
                    let answer = registry.answer(&query);
                    ASKED.with(|asked| asked.borrow_mut().push(query));
                    broker::reply(
                        plugin,
                        envelope.request,
                        OK,
                        psio::to_pssz(&answer.into_bytes()),
                    );
                }
                (HOST, "submit") => {
                    let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                    SUBMITTED.with(|s| {
                        s.borrow_mut().extend(
                            a.actions
                                .iter()
                                .map(|action| (action.method, action.data.clone())),
                        )
                    });
                    broker::reply(
                        plugin,
                        envelope.request,
                        OK,
                        psio::to_pssz(&psibase_client_plugin::host::Applied {
                            id: Some([0x71; 32]),
                            ..Default::default()
                        }),
                    );
                }
                (to, method) => panic!("the plugin asked {to} for {method}"),
            }
        }
    }
    panic!("no answer");
}

fn one(text: &str) -> Vec<u8> {
    psio::to_pssz(&(text.to_string(),))
}

fn host(registry: &Registry, account: &str) -> Result<Option<Host>, String> {
    call(registry, "host", one(account)).map(|bytes| psio::from_pssz(&bytes).unwrap())
}

fn list(registry: &Registry, method: &str, of: &str) -> Result<Vec<String>, String> {
    call(registry, method, one(of)).map(|bytes| psio::from_pssz(&bytes).unwrap())
}

fn my_cap(registry: &Registry, host: &str) -> Result<Cap, String> {
    call(registry, "my_cap", one(host)).map(|bytes| psio::from_pssz(&bytes).unwrap())
}

/// The fault this catches (gofractally/psibase#2718, `read_host`): whether
/// a row is the one asked about decided by comparing the TEXT the registry
/// writes for the row's account with the text it was asked for by. For a
/// host whose name is hashed the two are different texts of one account,
/// so the host, asked for by its name, was answered "not the account that
/// was asked about": a node that names such an account could not be
/// verified against the registry at all.
#[test]
fn a_host_whose_name_is_hashed_is_read_when_it_is_asked_for_by_its_name() {
    the_names_are_what_the_tests_take_them_for();
    let registry = Registry {
        hosts: vec![HASHED, READABLE],
        ..Registry::default()
    };
    // (Whoever asks: an account whose name reads back, and the host itself.)
    for user in [READABLE, HASHED] {
        sign_in(user);
        let read = host(&registry, HASHED)
            .unwrap_or_else(|why| panic!("as {user}: {why}"))
            .expect("the registry has its row");
        // The account is said as it was asked for: what the caller holds
        // its answer to.
        assert_eq!(read.account, HASHED);
        assert_eq!(read.name, format!("Host {}", account(HASHED).value));
        assert_eq!(
            (read.key.len(), read.domains.as_slice()),
            (33, &["psinet.example".to_string()][..])
        );
        assert_eq!(asked().len(), 1, "one read");
        // A host whose name reads back is read as ever.
        let read = host(&registry, READABLE).unwrap().expect("its row");
        assert_eq!(
            (read.account.as_str(), read.name),
            (READABLE, format!("Host {}", account(READABLE).value))
        );
        // And an account that is no host is none, hashed or not.
        assert_eq!(host(&registry, OTHER_HASHED).unwrap(), None);
    }
    // A row whose account is no account's text is nobody's row, whatever
    // was asked for.
    let nobodys = json!({ "data": { "host": { "account": "Host B" } } }).to_string();
    for asked_for in ["Host B", HASHED, READABLE] {
        let refused = hosts_client_plugin::read_host(asked_for, &nobodys).unwrap_err();
        assert!(
            refused
                .text()
                .contains("not the account that was asked about"),
            "{asked_for}: {}",
            refused.text()
        );
    }
}

/// The fault this catches (the same rule, where the registry answers a
/// LIST of accounts: `read_accounts`): every entry held to the rule for a
/// NAME, which the text of a hashed number is not. An account that lists
/// one host whose name is hashed was then told nothing of its hosts at all
/// ("a name that is not an account's"), and so was whoever asked who
/// claims a domain that such an account claims.
#[test]
fn a_list_with_a_host_whose_name_is_hashed_is_read() {
    the_names_are_what_the_tests_take_them_for();
    let registry = Registry {
        hosts: vec![HASHED, OTHER_HASHED, READABLE],
        lists: vec![(HASHED, vec![OTHER_HASHED, READABLE])],
        claims: vec![("psinet.example", vec![HASHED, READABLE, OTHER_HASHED])],
        ..Registry::default()
    };
    sign_in(HASHED);
    // The signed-in account's own list (asked for by the name it signed in with).
    assert_eq!(
        list(&registry, "hosts_of", "").unwrap(),
        vec![written(OTHER_HASHED), READABLE.to_string()]
    );
    let queries = asked();
    assert_eq!(queries.len(), 1);
    assert!(
        queries[0].contains(&format!("hostsOf(account: \"{HASHED}\")")),
        "{}",
        queries[0]
    );
    // Who claims a domain: each as the registry writes it, in its order.
    assert_eq!(
        list(&registry, "claimants", "psinet.example").unwrap(),
        vec![written(HASHED), READABLE.to_string(), written(OTHER_HASHED)]
    );
    // What is no account's text is still an error, not passed on: the
    // text of no number, a name with a capital or a space, nothing.
    for bad in [
        "#",
        "#lahl5g6q6hxi",
        "#LAHL5G6Q6HXIA",
        "host a",
        "Hosta",
        "",
    ] {
        let answer = json!({ "data": { "claimants": [READABLE, bad] } }).to_string();
        assert!(read_accounts("claimants", &answer).is_err(), "{bad:?}");
    }
}

/// The fault this catches (the same rule, where a CALLER names an
/// account): the text the registry itself gave for a host refused as "not
/// an account name" when it is handed back, so that a host whose name is
/// hashed could be listed and never asked about, given a cap, or reviewed.
#[test]
fn the_text_the_registry_gave_for_a_host_is_taken_where_a_host_is_named() {
    the_names_are_what_the_tests_take_them_for();
    let registry = Registry {
        hosts: vec![OTHER_HASHED, READABLE],
        lists: vec![(HASHED, vec![READABLE])],
        ..Registry::default()
    };
    sign_in(HASHED);
    // A host is asked about by the text a list of the registry gives for
    // it (the text of its number), and its row is said under that same
    // text: what the asker holds the row to.
    for name in [OTHER_HASHED, READABLE] {
        let text = written(name);
        let read = host(&registry, &text)
            .unwrap_or_else(|why| panic!("{text}: {why}"))
            .expect("a registered host");
        assert_eq!(read.account, text);
        assert_eq!(read.name, format!("Host {}", account(name).value));
    }
    asked();
    // Its cap for that host, and a cap set for it: the action carries the
    // host's number.
    let hashed_host = written(OTHER_HASHED);
    assert_eq!(my_cap(&registry, &hashed_host).unwrap().cap, "700");
    assert!(
        asked()[0].contains(&format!(
            "deposit(account: \"{HASHED}\", host: \"{hashed_host}\")"
        )),
        "the cap asked for is the signed-in account's with that host"
    );
    call(
        &registry,
        "set_cap",
        psio::to_pssz(&(hashed_host.clone(), "100".to_string())),
    )
    .unwrap();
    let sent = submitted();
    assert_eq!(sent.len(), 1);
    let cap: hosts::action_structs::setCap = psio::from_pssz(&sent[0].1).unwrap();
    assert_eq!(
        (sent[0].0, cap.host, cap.cap),
        (method!("setCap"), account(OTHER_HASHED), 100)
    );
    // An account's list is asked for by the text of its number too.
    assert_eq!(
        list(&registry, "hosts_of", &written(HASHED)).unwrap(),
        vec![READABLE.to_string()]
    );
    asked();
    // What is no account's text goes into no query.
    for bad in [
        "#",
        "#lahl5g6q6hxi",
        "#LAHL5G6Q6HXIA",
        "#lahl5g6q6hxia\"",
        "a\"b",
        "Host",
        "a b",
        "",
    ] {
        assert!(host_query(bad).is_err(), "{bad:?}");
        assert!(host(&registry, bad).is_err(), "{bad:?}");
    }
    assert!(
        asked().is_empty(),
        "and the registry was asked nothing for them"
    );
    // A row of another account than the one named by the text of its
    // number is refused like any other.
    for answered in [HASHED, READABLE] {
        let other = Registry {
            answers_with: Some(answered),
            ..Registry::default()
        };
        let refused = host(&other, &hashed_host)
            .expect_err(&format!("{hashed_host} answered with {answered}'s row"));
        assert!(
            refused.contains("not the account that was asked about"),
            "{hashed_host} answered with {answered}'s row: {refused}"
        );
    }
}

/// The faults this catches: the account left out of the comparison (any
/// row the node answers is taken for the one asked about); every account
/// whose name is hashed taken for every other; a row's text and the text
/// asked compared only where both are names.
#[test]
fn a_row_of_another_account_than_the_one_asked_about_is_still_refused() {
    the_names_are_what_the_tests_take_them_for();
    sign_in(HASHED);
    for (asked_for, answered) in [
        (HASHED.to_string(), OTHER_HASHED),
        (HASHED.to_string(), READABLE),
        (READABLE.to_string(), HASHED),
        (READABLE.to_string(), "hosta"),
    ] {
        let registry = Registry {
            answers_with: Some(answered),
            ..Registry::default()
        };
        let refused = host(&registry, &asked_for)
            .expect_err(&format!("{asked_for} answered with {answered}'s row"));
        assert!(
            refused.contains("not the account that was asked about"),
            "{asked_for} answered with {answered}'s row: {refused}"
        );
    }
    // (The same node, asked about the account whose row it answers: read.)
    let registry = Registry {
        answers_with: Some(READABLE),
        ..Registry::default()
    };
    assert!(host(&registry, READABLE).unwrap().is_some());
}

/// `read_cap` holds the answer to the two texts it ASKED with, and the
/// registry hands those two back as they were asked (`deposit`): so the
/// cap of an account whose name is hashed is read. (This was read as
/// right before it was run; here it is run.) The faults this catches: the
/// answer held to the text of the account's NUMBER, which the registry
/// does not write there; and an answer about another account or host
/// taken for the one asked.
#[test]
fn the_cap_of_an_account_whose_name_is_hashed_is_read() {
    the_names_are_what_the_tests_take_them_for();
    let registry = Registry::default();
    sign_in(HASHED);
    let cap = my_cap(&registry, "hostb").unwrap();
    assert_eq!(
        (cap.cap.as_str(), cap.drawn.as_str(), cap.month),
        ("700", "250", 202612)
    );
    assert!(
        asked()[0].contains(&format!("deposit(account: \"{HASHED}\", host: \"hostb\")")),
        "asked as the signed-in account"
    );
    // An answer about another account, or another host: refused.
    let answer = |account: &str, host: &str| {
        json!({ "data": { "deposit": {
            "account": account, "host": host, "cap": "700", "capLower": "0", "capLowerFrom": 0,
            "month": 202612, "drawnThisMonth": "250"
        } } })
        .to_string()
    };
    use hosts_client_plugin::read_cap;
    assert!(read_cap(HASHED, "hostb", &answer(HASHED, "hostb")).is_ok());
    for (account, host) in [
        (OTHER_HASHED, "hostb"),
        (READABLE, "hostb"),
        (HASHED, "hosta"),
        (HASHED, OTHER_HASHED),
    ] {
        assert!(
            read_cap(HASHED, "hostb", &answer(account, host)).is_err(),
            "{account} with {host}"
        );
    }
}
