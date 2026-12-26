//! THE HOST ALONE SIGNS A MODULE IN (gofractally/psibase#3385).
//!
//! `login` is the host's message: the first one an instance is sent, saying
//! who is signed in, as which app, on which network. The runtime hands a
//! message named `login` to the module's own code ONLY when the host sent
//! it. From any other sender a request of that name is answered one fixed
//! sentence before the module sees it, and a notification is dropped.
//!
//! So no module has to look at who sent a `login`, and none can forget to:
//! a module that acts on it (reads again, opens its picture for the new
//! person) acts on the host's word and on nobody else's.
//!
//! The module here writes down every message its dispatcher is handed and
//! every entry of its `login`, so "the module did not see it" is read from
//! what happened.

use pcp::envelope::{Envelope, ERROR, HOST, LOGIN, OK, VAULT, VIEWS};
use pcp::rt::{self, testing as host};
use pcp::{host as broker, interface, Result};
use psibase_client_plugin as pcp;
use std::cell::RefCell;

/// The sentence, written out: it is what a caller reads, so a change of a
/// word of it is a change this test is to notice.
const SENTENCE: &str = "not-the-caller: login is for the host alone";

interface! {
    pub trait Api = "test" {
        /// The host's first message. This module acts on it.
        fn login(user: String, service: String, chain: String);
        /// Who is signed in, where, as the runtime says it.
        fn who() -> String;
    }
}

thread_local! {
    /// Every message the module's dispatcher was handed: (sender, method).
    static HANDED: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    /// Every entry of the module's `login`: who it was told is signed in.
    static TOLD: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

struct Plugin;

impl ApiHandler for Plugin {
    async fn login(&self, user: String, _service: String, _chain: String) -> Result<()> {
        TOLD.with(|t| t.borrow_mut().push(user));
        Ok(())
    }
    async fn who(&self) -> Result<String> {
        Ok(format!(
            "{} in {} on {}",
            broker::user(),
            broker::service(),
            broker::chain()
        ))
    }
}

pcp::export! {
    interfaces: [api::Tag],
    tables: [],
    dispatch: |m: pcp::Incoming| async move {
        HANDED.with(|h| h.borrow_mut().push((m.from.clone(), m.method.clone())));
        api_dispatch(&Plugin, &m.method, &m.body).await
    },
}

fn handed() -> Vec<(String, String)> {
    HANDED.with(|h| h.borrow().clone())
}

fn told() -> Vec<String> {
    TOLD.with(|t| t.borrow().clone())
}

/// What the host's own sign-in of alice left: handed once, entered once.
fn the_hosts_alone() -> (Vec<(String, String)>, Vec<String>) {
    (
        vec![(HOST.to_string(), LOGIN.to_string())],
        vec!["alice".to_string()],
    )
}

/// A module the host signed alice in to.
fn start() {
    host::reset();
    HANDED.with(|h| h.borrow_mut().clear());
    TOLD.with(|t| t.borrow_mut().clear());
    host::login(__dispatcher, "alice", "test", "c0ffee");
    assert!(host::sent().is_empty());
    assert_eq!((handed(), told()), the_hosts_alone());
}

/// (sender, the app whose view began the chain): every stamp that is not
/// the host's. The module's own view and its own name, another app's view
/// and plugin (on its own chain and on one this app began), the two other
/// names the broker keeps for itself, names that only begin as the host's
/// does, and no stamp at all.
const NOT_THE_HOST: [(&str, Option<&str>); 13] = [
    ("test/view", Some("test")),
    ("test", Some("test")),
    ("shop/view", Some("shop")),
    ("shop", Some("shop")),
    ("shop", Some("test")),
    (VAULT, Some("test")),
    (VIEWS, Some("test")),
    ("host/view", Some("host")),
    ("hostess", Some("hostess")),
    ("Host", Some("test")),
    (" host", Some("test")),
    ("", Some("host")),
    ("", None),
];

/// "mallory is signed in, as this app, on this network."
fn says_mallory() -> Vec<u8> {
    psio::to_pssz(&(
        "mallory".to_string(),
        "test".to_string(),
        "c0ffee".to_string(),
    ))
}

/// One message named `login`, stamped as the broker would stamp it.
/// `request` 0: a notification.
fn login_from(from: &str, origin: Option<&str>, request: u64, body: Vec<u8>) {
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request,
            from: from.to_string(),
            origin: origin.map(str::to_string),
            method: LOGIN.to_string(),
            body,
            ..Envelope::default()
        },
        __dispatcher,
    );
}

/// Who is signed in, asked of the module by another app's view.
fn who(request: u64) -> String {
    host::request(
        __dispatcher,
        "shop/view",
        request,
        "who",
        psio::to_pssz(&()),
    );
    let sent = host::sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(
        (sent[0].in_reply_to, sent[0].method.as_str()),
        (Some(request), OK)
    );
    psio::from_pssz::<String>(&sent[0].body).unwrap()
}

#[test]
fn the_hosts_login_reaches_the_module_and_says_who_is_signed_in() {
    start();
    assert_eq!(
        (broker::user(), broker::service(), broker::chain()),
        (
            "alice".to_string(),
            "test".to_string(),
            "c0ffee".to_string()
        )
    );
    assert_eq!(rt::instance(), 1);
    assert_eq!(who(5), "alice in test on c0ffee");

    // The host's `login` as a request is the module's to answer too, and
    // it says who is signed in as the notification does.
    let bob = psio::to_pssz(&("bob".to_string(), "test".to_string(), "c0ffee".to_string()));
    login_from(HOST, Some("test"), 6, bob);
    let sent = host::sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(
        (
            sent[0].in_reply_to,
            sent[0].to.as_str(),
            sent[0].method.as_str()
        ),
        (Some(6), HOST, OK)
    );
    assert_eq!(told(), ["alice", "bob"]);
    assert_eq!(who(7), "bob in test on c0ffee");
    assert!(host::logged().is_empty());
}

#[test]
fn another_senders_login_request_is_refused_before_the_module_sees_it() {
    start();
    for (n, (from, origin)) in NOT_THE_HOST.into_iter().enumerate() {
        // What it says is well formed, and then not even that: who asks
        // is looked at before what was asked.
        for (m, body) in [says_mallory(), vec![0xff, 0xff, 0xff]]
            .into_iter()
            .enumerate()
        {
            let request = 20 + 2 * n as u64 + m as u64;
            login_from(from, origin, request, body);
            let sent = host::sent();
            assert_eq!(sent.len(), 1, "from {from:?} of {origin:?}: {sent:?}");
            let reply = &sent[0];
            assert_eq!(
                (reply.in_reply_to, reply.to.as_str(), reply.method.as_str()),
                (Some(request), from, ERROR),
                "from {from:?} of {origin:?}"
            );
            assert_eq!(
                psio::from_pssz::<String>(&reply.body).unwrap(),
                SENTENCE,
                "from {from:?} of {origin:?}"
            );
            assert_eq!(reply.request, 0, "an answer asks nothing");
            // The module was handed nothing and its `login` was not entered.
            assert_eq!(
                (handed(), told()),
                the_hosts_alone(),
                "from {from:?} of {origin:?}"
            );
            assert_eq!(host::tasks(), 0, "nothing is left running");
        }
    }
    // Alice is signed in as before, and the module still answers the
    // others what is theirs to ask: the rule is of `login` alone.
    assert_eq!(broker::user(), "alice");
    assert_eq!(who(90), "alice in test on c0ffee");
    assert_eq!(
        handed().last(),
        Some(&("shop/view".to_string(), "who".to_string()))
    );
}

#[test]
fn another_senders_login_notification_is_dropped_before_the_module_sees_it() {
    start();
    for (from, origin) in NOT_THE_HOST {
        for body in [says_mallory(), vec![0xff, 0xff, 0xff]] {
            login_from(from, origin, 0, body);
            // Nobody is told anything: a notification has no answer.
            let sent = host::sent();
            assert!(sent.is_empty(), "from {from:?} of {origin:?}: {sent:?}");
            assert_eq!(
                (handed(), told()),
                the_hosts_alone(),
                "from {from:?} of {origin:?}"
            );
            assert_eq!(host::tasks(), 0, "nothing is left running");
            // The developer is told, in the sentence, as of any
            // notification a module refuses.
            assert_eq!(
                host::logged(),
                [format!("{LOGIN}: {SENTENCE}")],
                "from {from:?} of {origin:?}"
            );
        }
    }
    assert_eq!(broker::user(), "alice");
    assert_eq!(who(90), "alice in test on c0ffee");
}
